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
    let instructions = hello["instructions"].as_str().unwrap();
    for part in ["Scope Width", "range1=5V", "screen=scope", "tool guide"] {
        assert!(instructions.contains(part), "{part}: {instructions}");
    }

    let tools = ask(2, "tools/list", serde_json::json!({}));
    let mut names: Vec<_> =
        tools["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    names.sort();
    let all = [
        "change_settings",
        "get_settings",
        "guide",
        "lissajous",
        "list_scopes",
        "load_state",
        "measure",
        "record",
        "save_picture",
        "save_state",
        "spectrum",
        "tuner",
        "voltmeter",
    ];
    assert_eq!(names, all);

    // The guide, whatever is in it: as resources, as a tool and for the prompt.
    let resources = ask(20, "resources/list", serde_json::json!({}));
    let resources = resources["resources"].as_array().unwrap();
    assert!(resources.len() > 1, "{resources:?}");
    let templates = ask(21, "resources/templates/list", serde_json::json!({}));
    assert_eq!(templates["resourceTemplates"][0]["uriTemplate"], "labor-scope://guide/{topic}");
    for resource in resources {
        let uri = resource["uri"].as_str().unwrap();
        let read = ask(22, "resources/read", serde_json::json!({"uri": uri}));
        let text = read["contents"][0]["text"].as_str().unwrap();
        let topic = uri.strip_prefix("labor-scope://guide").unwrap().trim_start_matches('/');
        assert!(instructions.contains(topic) && !text.is_empty(), "{topic}");
        let arguments = match topic {
            "" => serde_json::json!({}),
            topic => serde_json::json!({"topic": topic}),
        };
        let tool =
            ask(23, "tools/call", serde_json::json!({"name": "guide", "arguments": arguments}));
        assert_eq!(tool["content"][0]["text"], text);
        assert!(!tool["isError"].as_bool().unwrap_or(false), "{tool}");
    }
    let nothing =
        ask(24, "resources/read", serde_json::json!({"uri": "labor-scope://guide/nothing"}));
    assert!(nothing.is_null(), "an error has no result: {nothing}");
    let prompts = ask(25, "prompts/list", serde_json::json!({}));
    let prompt = &prompts["prompts"][0];
    assert_eq!(prompt["name"], "help-me-with-the-labor");
    assert_eq!(
        (&prompt["arguments"][0]["name"], &prompt["arguments"][0]["required"]),
        (&"goal".into(), &false.into())
    );
    for arguments in [serde_json::json!({}), serde_json::json!({"goal": "build a filter"})] {
        let params = serde_json::json!({"name": "help-me-with-the-labor", "arguments": arguments});
        let help = ask(26, "prompts/get", params);
        let text = help["messages"][0]["content"]["text"].as_str().unwrap();
        let goal = arguments["goal"].as_str().unwrap_or("Ask me first");
        assert!(text.contains(goal) && text.contains("## Topics"), "{text}");
    }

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
    let screen = call(14, "change_settings", serde_json::json!({"settings": {"screen": "tuner"}}));
    assert_eq!(screen["structuredContent"]["settings"]["screen"], "tuner", "{screen}");

    // Each call has a new demo, so nothing is saved yet.
    let about = &settings["structuredContent"];
    assert_eq!(
        (&about["filled_states"], &about["firmware"]),
        (&serde_json::json!([]), &"2.0".into())
    );
    let saved = call(15, "save_state", serde_json::json!({"number": 2}));
    assert_eq!(saved["structuredContent"]["filled_states"], serde_json::json!([2]), "{saved}");
    let empty = call(16, "load_state", serde_json::json!({"number": 2}));
    assert!(empty["content"][0]["text"].as_str().unwrap().contains("is empty"), "{empty}");
    assert_eq!(call(17, "save_state", serde_json::json!({"number": 9}))["isError"], true);

    let spectrum = &call(30, "spectrum", serde_json::json!({}))["structuredContent"]["channels"][0];
    assert!(
        (spectrum["strongest"][0]["hertz"].as_f64().unwrap() - 440.0).abs() < 20.0,
        "{spectrum}"
    );
    assert!(spectrum["amplitudes"].is_null(), "too many numbers for an AI");
    let levels = &call(31, "voltmeter", serde_json::json!({"seconds": 0.3}))["structuredContent"];
    assert!(
        (levels["channels"][1]["rms"]["now"].as_f64().unwrap() - 2.31).abs() < 0.02,
        "{levels}"
    );
    assert_eq!(call(32, "voltmeter", serde_json::json!({"seconds": 0}))["isError"], true);
    let notes = &call(33, "tuner", serde_json::json!({}))["structuredContent"]["channels"];
    assert_eq!((&notes[0]["name"], &notes[1]["name"]), (&"A4".into(), &"A3".into()), "{notes}");
    assert!(notes[2].is_null(), "{notes}");
    let figure = &call(34, "lissajous", serde_json::json!({"points": 50}))["structuredContent"];
    assert_eq!(figure["points"].as_array().unwrap().len(), 50, "{figure}");
    assert_eq!(call(35, "lissajous", serde_json::json!({"points": 9000}))["isError"], true);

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
    for name in json.as_object().unwrap().keys() {
        let found = table.lines().filter(|l| l.split_whitespace().next() == Some(name)).count();
        assert_eq!(found, 1, "{name}: {table}");
    }
    assert!(table.contains("filled states") && table.contains("Lissajous\n"), "{table}");

    let set = program(&["set", "--demo", "time=5", "range=200mV", "position=900"]);
    let text = String::from_utf8(set.stdout).unwrap();
    assert_eq!(text, "time=5ms\nrange1=200mV\nrange2=200mV\nrange3=200mV\nposition=512\n");
    assert!(String::from_utf8_lossy(&set.stderr).contains("position: the Scope cannot do 900"));
    assert!(!program(&["set", "--demo", "time=fast"]).status.success());
    // The second one is meant, so this is no surprise.
    let set = program(&["set", "--demo", "range=1V", "range2=500mV"]);
    assert_eq!(String::from_utf8(set.stdout).unwrap(), "range1=1V\nrange3=1V\nrange2=500mV\n");
    assert!(set.stderr.is_empty());

    let screen = |args: &[&str]| String::from_utf8(program(args).stdout).unwrap();
    assert_eq!(screen(&["screen", "--demo"]), "scope\n");
    assert_eq!(screen(&["screen", "tuner", "--demo"]), "screen=tuner\n");
    assert!(!program(&["screen", "calibration", "--demo"]).status.success());

    let list = screen(&["state", "list", "--demo"]);
    assert!(list.lines().count() == 8 && list.starts_with("1 empty"), "{list}");
    assert!(program(&["state", "save", "3", "--demo"]).status.success());
    let empty = program(&["state", "load", "3", "--demo"]);
    assert!(!empty.status.success());
    assert!(String::from_utf8_lossy(&empty.stderr).contains("State 3 of the Scope is empty"));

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

#[test]
fn other_screens() {
    for command in ["spectrum", "voltmeter", "tuner"] {
        let out = program(&[command, "--demo"]);
        assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
        let table = String::from_utf8(out.stdout).unwrap();
        assert_eq!(table.lines().count(), 4, "{table}");
    }
    let json = |command| {
        let out = program(&[command, "--demo", "--json"]);
        serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()["channels"].clone()
    };
    assert_eq!(json("spectrum")[0]["amplitudes"].as_array().unwrap().len(), 512);
    assert_eq!(json("tuner")[0]["name"], "A4");
    assert!((json("voltmeter")[1]["rms"]["max"].as_f64().unwrap() - 2.31).abs() < 0.02);

    let path = std::env::temp_dir().join(format!("labor-scope-figure-{}.csv", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let file = path.to_str().unwrap();
    assert!(program(&["lissajous", "--demo", file]).status.success());
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("right_ch1_v,up_ch2_v\n"), "{text}");
    assert_eq!(text.lines().count(), 1 + 500);
    assert!(!program(&["lissajous", "--demo", file]).status.success(), "it exists already");
    assert!(program(&["lissajous", "--demo", file, "--overwrite"]).status.success());
    std::fs::remove_file(path).unwrap();
}

#[test]
fn the_manual_has_every_command() {
    let text = String::from_utf8(program(&["man"]).stdout).unwrap();
    for command in ["watch", "set", "state load", "record", "mcp"] {
        let title = format!("LABOR-SCOPE {}\n", command.to_uppercase());
        assert!(text.contains(&title), "{command}");
    }
    assert!(text.contains("range1=5V|4V") && !text.contains('\x1b'));
    let page = String::from_utf8(program(&["man", "--roff"]).stdout).unwrap();
    assert!(page.starts_with(".TH ") && page.contains("\\&Usage: labor\\-scope record"));
}
