//! Runs the program itself: the commands, and the MCP server as a client would.

use std::{
    io::{BufRead, BufReader, Write},
    process::{Command, Output, Stdio},
};

fn program(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_labor-scope")).args(args).output().unwrap()
}

#[test]
fn commands() {
    let out = program(&["measure", "--demo", "--json"]);
    assert!(out.status.success(), "{out:?}");
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let hertz = json["channels"][0]["frequency"].as_f64().unwrap();
    assert!((hertz - 440.0).abs() < 2.0, "{hertz}");

    let table = String::from_utf8(program(&["measure", "--demo"]).stdout).unwrap();
    assert_eq!(table.lines().count(), 4, "{table}");

    let wrong = program(&["measure", "--demo", "--range", "7V"]);
    assert!(!wrong.status.success());
    assert!(String::from_utf8_lossy(&wrong.stderr).contains("the Scope has 5V"), "{wrong:?}");

    // Someone who reads only part of the output is no error.
    let mut early = Command::new(env!("CARGO_BIN_EXE_labor-scope"));
    let mut early = early.args(["measure", "--demo"]).stdout(Stdio::piped()).spawn().unwrap();
    drop(early.stdout.take());
    assert!(early.wait().unwrap().success());
}

#[test]
fn mcp_server() {
    let mut server = Command::new(env!("CARGO_BIN_EXE_labor-scope"))
        .args(["mcp", "--demo", "--time", "10", "--range", "1V"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut to = server.stdin.take().unwrap();
    let mut from = BufReader::new(server.stdout.take().unwrap()).lines();
    let mut ask = |id: u32, method: &str, params: serde_json::Value| {
        let request =
            serde_json::json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        writeln!(to, "{request}").unwrap();
        let answer: serde_json::Value =
            serde_json::from_str(&from.next().unwrap().unwrap()).unwrap();
        assert_eq!(answer["id"], id, "{answer}");
        if method == "initialize" {
            writeln!(to, r#"{{"jsonrpc":"2.0","method":"notifications/initialized"}}"#).unwrap();
        }
        answer["result"].clone()
    };
    let hello = ask(
        1,
        "initialize",
        serde_json::json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}}),
    );
    assert_eq!(hello["serverInfo"]["name"], "labor-scope");
    assert!(hello["instructions"].as_str().unwrap().contains("Scope Width"));

    let tools = ask(2, "tools/list", serde_json::json!({}));
    let mut names: Vec<_> =
        tools["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    names.sort();
    let all =
        ["change_settings", "get_settings", "list_scopes", "measure", "record", "save_picture"];
    assert_eq!(names, all);

    let mut call = |id, name: &str, arguments: serde_json::Value| {
        ask(id, "tools/call", serde_json::json!({"name": name, "arguments": arguments}))
    };
    let measured = call(3, "measure", serde_json::json!({}));
    let channels = &measured["structuredContent"]["channels"];
    // The demo says its own settings, so those of the command line and of a call do nothing.
    assert!((channels[0]["frequency"].as_f64().unwrap() - 440.0).abs() < 2.0, "{measured}");
    assert!((channels[2]["max"].as_f64().unwrap() > 0.9), "{measured}");
    let slow = call(10, "measure", serde_json::json!({"time_ms": 10}));
    let hertz = slow["structuredContent"]["channels"][0]["frequency"].as_f64().unwrap();
    assert!((hertz - 440.0).abs() < 2.0, "{slow}");
    assert!(channels[0]["low"].is_null(), "no waveform unless asked for");

    let wave =
        call(4, "measure", serde_json::json!({"waveform": true, "width": 256, "range": [5, 1, 1]}));
    assert_eq!(wave["structuredContent"]["channels"][1]["low"].as_array().unwrap().len(), 512);

    let path = std::env::temp_dir().join(format!("labor-scope-mcp-{}.csv", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let arguments = serde_json::json!({"path": path, "seconds": 0.1});
    let recorded = call(5, "record", arguments.clone());
    let recorded = &recorded["structuredContent"];
    assert!((recorded["seconds"].as_f64().unwrap() - 0.1).abs() < 0.001, "{recorded}");
    assert!(recorded["lost"] == 0 && recorded["gaps"] == 0 && recorded["pictures"].is_null());
    assert_eq!(std::fs::read_to_string(&path).unwrap().lines().count(), 1 + 4805);
    let again = call(6, "record", arguments);
    assert_eq!(again["isError"], true, "{again}");
    assert!(again["content"][0]["text"].as_str().unwrap().contains("already exists"), "{again}");
    std::fs::remove_file(path).unwrap();

    let settings = call(11, "get_settings", serde_json::json!({}));
    assert_eq!(settings["structuredContent"]["settings"]["time"], "1ms", "{settings}");
    let change = serde_json::json!({"settings": {"time": 5, "range2": "500mV", "level": -1.5}});
    let changed = &call(12, "change_settings", change)["structuredContent"]["settings"];
    assert_eq!(
        [&changed["time"], &changed["range2"], &changed["level"]],
        ["5ms", "500mV", "-1.5V"]
    );
    let wrong = call(13, "change_settings", serde_json::json!({"settings": {"speed": 5}}));
    assert!(wrong["content"][0]["text"].as_str().unwrap().contains("speed: unknown"), "{wrong}");

    for wrong in [
        serde_json::json!({"range": [7]}),
        serde_json::json!({"offset": [30]}),
        serde_json::json!({"time_ms": 0}),
        serde_json::json!({"width": 100}),
        serde_json::json!({"time": 10}),
    ] {
        assert_eq!(call(7, "measure", wrong.clone())["isError"], true, "{wrong}");
    }
    let relative = serde_json::json!({"path": "take.csv", "seconds": 0.1});
    assert_eq!(call(8, "record", relative.clone())["isError"], true);
    let relative = serde_json::json!({"path": "take.csv"});
    assert_eq!(call(9, "save_picture", relative)["isError"], true);
    drop(to);
    assert!(server.wait().unwrap().success());
}

#[test]
fn settings_and_recording() {
    let out = program(&["settings", "--demo", "--json"]);
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!((&json["run"], &json["range3"]), (&"running".into(), &"5V".into()));
    let table = String::from_utf8(program(&["settings", "--demo"]).stdout).unwrap();
    assert_eq!(table.lines().count(), 22, "{table}");

    let set = program(&["set", "--demo", "time=5", "range=200mV", "position=900"]);
    let text = String::from_utf8(set.stdout).unwrap();
    assert_eq!(text, "time=5ms\nrange1=200mV\nrange2=200mV\nrange3=200mV\nposition=512\n");
    assert!(String::from_utf8_lossy(&set.stderr).contains("position: the Scope cannot do 900"));
    assert!(!program(&["set", "--demo", "time=fast"]).status.success());
    // The second one is meant, so this is no surprise.
    let set = program(&["set", "--demo", "range=1V", "range2=500mV"]);
    assert_eq!(String::from_utf8(set.stdout).unwrap(), "range1=1V\nrange3=1V\nrange2=500mV\n");
    assert!(set.stderr.is_empty());

    let path = std::env::temp_dir().join(format!("labor-scope-take-{}.wav", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let out = program(&["record", "--demo", path.to_str().unwrap(), "--seconds", "1.5"]);
    assert!(out.status.success(), "{out:?}");
    let bytes = std::fs::read(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    let number = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
    let samples = (48_048.048_f64 * 1.5).round() as usize;
    assert_eq!((number(40), number(4)), (12 * samples, bytes.len() - 8));
    assert_eq!((bytes.len(), number(24)), (44 + 12 * samples, 48_048));
    // A sawtooth of 8 volts on channel 2, with 10 V as full scale.
    let second = bytes[44..].as_chunks::<4>().0.iter().skip(1).step_by(3);
    let high = second.map(|&b| f32::from_le_bytes(b)).fold(f32::MIN, f32::max);
    assert!((high - 0.4).abs() < 0.01, "{high}");
}
