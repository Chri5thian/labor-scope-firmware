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
    assert_eq!(names, ["list_scopes", "measure", "record", "save_picture"]);

    let mut call = |id, name: &str, arguments: serde_json::Value| {
        ask(id, "tools/call", serde_json::json!({"name": name, "arguments": arguments}))
    };
    let measured = call(3, "measure", serde_json::json!({}));
    let channels = &measured["structuredContent"]["channels"];
    // With the settings of the command line, and those of the call before them.
    assert!((channels[0]["frequency"].as_f64().unwrap() - 44.0).abs() < 0.2, "{measured}");
    assert!((channels[2]["max"].as_f64().unwrap() < 0.7), "{measured}");
    let fast = call(10, "measure", serde_json::json!({"time_ms": 1}));
    let hertz = fast["structuredContent"]["channels"][0]["frequency"].as_f64().unwrap();
    assert!((hertz - 440.0).abs() < 2.0, "{fast}");
    assert!(channels[0]["low"].is_null(), "no waveform unless asked for");

    let wave =
        call(4, "measure", serde_json::json!({"waveform": true, "width": 256, "range": [5, 1, 1]}));
    assert_eq!(wave["structuredContent"]["channels"][1]["low"].as_array().unwrap().len(), 256);

    let path = std::env::temp_dir().join(format!("labor-scope-mcp-{}.csv", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let arguments = serde_json::json!({"path": path, "seconds": 0.1});
    let recorded = call(5, "record", arguments.clone());
    assert!(recorded["structuredContent"]["pictures"].as_u64().unwrap() > 1, "{recorded}");
    let again = call(6, "record", arguments);
    assert_eq!(again["isError"], true, "{again}");
    assert!(again["content"][0]["text"].as_str().unwrap().contains("already exists"), "{again}");
    std::fs::remove_file(path).unwrap();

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
