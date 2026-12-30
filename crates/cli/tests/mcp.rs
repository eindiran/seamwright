//! The MCP server, driven with plain JSON as a client sends it.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{Value, json};

struct Client {
    server: Child,
    to: Option<ChildStdin>,
    from: BufReader<ChildStdout>,
    last: u64,
}

impl Client {
    fn start() -> (Self, Value) {
        let mut server = Command::new(env!("CARGO_BIN_EXE_seamwright"))
            .arg("mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("the server starts");
        let mut client = Self {
            to: server.stdin.take(),
            from: BufReader::new(server.stdout.take().expect("a pipe")),
            server,
            last: 0,
        };
        let who = json!({"name": "test", "version": "1"});
        let hello = json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": who});
        let answer = client.ask("initialize", &hello);
        client.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        (client, answer["result"].clone())
    }

    fn send(&mut self, message: &Value) {
        let to = self.to.as_mut().expect("the input is open");
        writeln!(to, "{message}").expect("the server reads");
    }

    fn begin(&mut self, method: &str, params: &Value) -> u64 {
        self.last += 1;
        let id = self.last;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        id
    }

    fn ask(&mut self, method: &str, params: &Value) -> Value {
        let id = self.begin(method, params);
        loop {
            let mut line = String::new();
            let count = self.from.read_line(&mut line).expect("the output is text");
            assert!(count > 0, "the server ended without an answer");
            let answer: Value = serde_json::from_str(&line).expect("only the protocol is printed");
            if answer["id"] == id {
                return answer;
            }
        }
    }

    fn call(&mut self, tool: &str, arguments: &Value) -> Value {
        self.ask("tools/call", &json!({"name": tool, "arguments": arguments}))
    }

    /// The text of a tool's answer, and whether it is an error.
    fn told(&mut self, tool: &str, arguments: &Value) -> (String, bool) {
        let answer = self.call(tool, arguments);
        let result = &answer["result"];
        let text = result["content"][0]["text"].as_str();
        let text = text.unwrap_or_else(|| panic!("{tool} said {answer}"));
        (text.to_owned(), result["isError"] == true)
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.server.kill();
        let _ = self.server.wait();
    }
}

#[test]
fn every_tool_says_what_it_takes() {
    let (mut client, hello) = Client::start();
    assert_eq!(hello["serverInfo"]["name"], "seamwright");
    let instructions = hello["instructions"].as_str().unwrap();
    let answer = client.ask("tools/list", &json!({}));
    let tools = answer["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        [
            "check_design",
            "export_design",
            "plan_steps",
            "render_design"
        ]
    );
    let skill = include_str!("../../../skills/seamwright/SKILL.md");
    for tool in tools {
        let name = tool["name"].as_str().unwrap();
        assert!(instructions.contains(name), "the instructions name {name}");
        assert!(skill.contains(name), "the skill names {name}");
        let reads = name != "export_design";
        assert_eq!(tool["annotations"]["readOnlyHint"], reads, "{name}");
        let schema = &tool["inputSchema"];
        assert_eq!(schema["additionalProperties"], false, "{tool}");
        for (field, property) in schema["properties"].as_object().unwrap() {
            let has_text = property["description"].is_string() || property["$ref"].is_string();
            assert!(has_text, "{name}: {field} is {property}");
        }
    }
}

/// Antigravity wants a version. Claude Code goes by the commit when there is none, and would take a
/// version that stays the same for no update.
#[test]
fn the_plugins_have_the_version_that_their_program_goes_by() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let manifest = |path: &str| -> Value {
        let text = std::fs::read_to_string(root.join(path)).expect("a manifest");
        serde_json::from_str(&text).expect("valid JSON")
    };
    assert_eq!(
        manifest("plugin.json")["version"],
        env!("CARGO_PKG_VERSION")
    );
    let claude = manifest("claude/.claude-plugin/plugin.json");
    assert_eq!(claude["name"], "seamwright");
    assert_eq!(claude.get("version"), None);
}

/// A design with a mistake is checked, mended, and handed over, with the same server all the time.
#[test]
fn an_agent_mends_a_design_and_hands_it_over() {
    let folder = tempfile::tempdir().unwrap();
    let right = include_str!("trials/products/stuff_sack.star");
    let hem = "hem(body.top, depth = tunnel, folds = 2)\n";
    assert!(right.contains(hem), "the design has a hem to forget");
    let sack = folder.path().join("sack.star");
    std::fs::write(&sack, right.replace(hem, "")).unwrap();
    let to = folder.path().join("patterns");
    let (mut client, _) = Client::start();

    // A design with errors is a result, and can be looked at.
    let (said, is_error) = client.told("check_design", &json!({"file": sack}));
    assert!(
        !is_error && said.contains("error[unfinished-edge]"),
        "{said}"
    );
    assert!(!said.contains("Sew:"), "{said}");
    let picture = |answer: &Value| answer["result"]["content"][0]["data"].clone();
    let first = picture(&client.call("render_design", &json!({"file": sack})));
    assert!(first.as_str().unwrap().starts_with("iVBORw0KGgo"), "a PNG");

    // It is not written.
    let export = json!({"file": sack, "output_dir": to, "size": "M", "paper": "letter"});
    let (said, is_error) = client.told("export_design", &export);
    assert!(
        is_error && said.contains("error[unfinished-edge]"),
        "{said}"
    );
    assert!(!to.exists());

    std::fs::write(&sack, right).unwrap();
    let (said, is_error) = client.told("plan_steps", &json!({"file": sack}));
    assert!(!is_error && said.contains("order of steps"), "{said}");
    let (said, _) = client.told("check_design", &json!({"file": sack}));
    assert!(said.contains("stuff sack L: 0 errors"), "{said}");
    let large = picture(&client.call("render_design", &json!({"file": sack, "size": "L"})));
    assert_ne!(
        large,
        picture(&client.call("render_design", &json!({"file": sack})))
    );
    let (said, is_error) = client.told("export_design", &export);
    let files = said.lines().filter_map(|line| line.strip_prefix("wrote "));
    let files: Vec<&Path> = files.map(Path::new).collect();
    // The PDF, two files for a print shop, and a base and a body.
    assert_eq!((is_error, files.len()), (false, 5), "{said}");
    assert!(files.iter().all(|file| file.is_file()), "{said}");
}

#[test]
fn a_wrong_call_is_explained() {
    let (mut client, _) = Client::start();
    // Windows wants a drive in an absolute path.
    let none = std::env::temp_dir().join("none").join("a.star");
    let reading = format!("reading {}", none.display());
    for (tool, arguments, part) in [
        (
            "check_design",
            json!({"file": "a.star"}),
            "\"a.star\" is not an absolute path",
        ),
        ("check_design", json!({"file": none}), reading.as_str()),
        (
            "export_design",
            json!({"file": none, "output_dir": "out"}),
            "output_dir is not an absolute path",
        ),
    ] {
        let (why, is_error) = client.told(tool, &arguments);
        assert!(is_error && why.contains(part), "{arguments}: {why}");
    }
    let answer = client.call("check_design", &json!({"file": "/a.star", "zoom": 2}));
    assert!(
        answer.to_string().contains("unknown field `zoom`"),
        "{answer}"
    );
}
