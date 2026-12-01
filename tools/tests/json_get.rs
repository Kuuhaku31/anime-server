
// tools/tests/json_get.rs
// 针对 `json_get` 可执行文件的集成测试.

//
// 测试内容对应 README.md 中 `json_get` 一节描述的用法和示例.

use std::io::Write;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

/// 返回 JSON 路径测试的输入文件位置.
fn fixture_path() -> String {
    format!(
        "{}/tests/fixtures/object.json",
        env!("CARGO_MANIFEST_DIR")
    )
}

/// 通过命令行传入路径表达式并收集输出和退出码.
fn run_arg(json_path: &str) -> (String, String, i32) {
    let input = format!("{}:{}", fixture_path(), json_path);

    let output = Command::new(env!("CARGO_BIN_EXE_json_get"))
        .arg(&input)
        .output()
        .expect("执行 json_get 失败");

    (
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
        output.status.code().unwrap_or(-1),
    )
}

/// 通过标准输入传入路径表达式并收集输出和退出码.
fn run_stdin(input: &str) -> (String, String, i32) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_json_get"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("启动 json_get 失败");

    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();

    let output = child.wait_with_output().expect("等待 json_get 失败");

    (
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
        output.status.code().unwrap_or(-1),
    )
}

/// 空路径应返回完整的原始 JSON.
#[test]
fn empty_path_returns_whole_json() {
    let (stdout, _, code) = run_arg("");

    assert_eq!(code, 0);
    assert!(stdout.contains("\"subject\""));
    assert!(stdout.contains("\"episodes\""));
}

/// 单字段路径应保留原始对象层级.
#[test]
fn single_field_path() {
    let (stdout, _, code) = run_arg("subject/date");

    assert_eq!(code, 0);
    assert_json_output(&stdout, json!({"subject": {"date": "2013-04-01"}}));
}

/// 字段集合应支持以空格分隔字段名.
#[test]
fn group_with_space_separator() {
    let (stdout, _, code) = run_arg("subject/{date name}");

    assert_eq!(code, 0);
    assert_json_output(&stdout, json!({
        "subject": {"date": "2013-04-01", "name": "Anime Name"}
    }));
}

/// 字段集合应支持以逗号分隔字段名.
#[test]
fn group_with_comma_separator() {
    let (stdout, _, code) = run_arg("subject/{date, name}");

    assert_eq!(code, 0);
    assert_json_output(&stdout, json!({
        "subject": {"date": "2013-04-01", "name": "Anime Name"}
    }));
}

/// 数组字段应逐项映射, 缺失字段以空对象占位.
#[test]
fn array_field_auto_maps_and_keeps_empty_object_when_missing() {
    let (stdout, _, code) = run_arg("episodes/airdate");

    assert_eq!(code, 0);
    assert_json_output(&stdout, json!({
        "episodes": [
            {"airdate": "2013-04-07"},
            {"airdate": "2013-04-14"},
            {}
        ]
    }));
}

/// 数组筛选应只保留匹配项并提取指定字段.
#[test]
fn array_filter_with_group_fields() {
    let (stdout, _, code) = run_arg("episodes[duration=1500]/{name airdate}");

    assert_eq!(code, 0);
    assert_json_output(&stdout, json!({
        "episodes": [
            {"name": "Episode Name A", "airdate": "2013-04-07"},
            {"name": "Episode Name C"}
        ]
    }));
}

/// 嵌套字段集合应合并多条路径的结果.
#[test]
fn recursive_group_combines_multiple_paths() {
    let (stdout, _, code) = run_arg("{subject/date episodes[duration=1500]/{name airdate}}");

    assert_eq!(code, 0);
    assert_json_output(&stdout, json!({
        "subject": {"date": "2013-04-01"},
        "episodes": [
            {"name": "Episode Name A", "airdate": "2013-04-07"},
            {"name": "Episode Name C"}
        ]
    }));
}

/// 不存在的字段应返回空对象.
#[test]
fn missing_field_returns_empty_object() {
    let (stdout, _, code) = run_arg("subject/nonexistent");

    assert_eq!(code, 0);
    assert_json_output(&stdout, json!({}));
}

/// 空字段集合应保留父对象并返回空内容.
#[test]
fn empty_group_returns_empty_object() {
    let (stdout, _, code) = run_arg("subject/{}");

    assert_eq!(code, 0);
    assert_json_output(&stdout, json!({"subject": {}}));
}

/// 标准输入应与命令行参数使用相同的路径处理规则.
#[test]
fn stdin_input_is_supported() {
    let (stdout, _, code) = run_stdin(&format!("{}:subject/date", fixture_path()));

    assert_eq!(code, 0);
    assert_json_output(&stdout, json!({"subject": {"date": "2013-04-01"}}));
}

/// 不存在的输入文件应产生明确错误和失败退出码.
#[test]
fn nonexistent_file_reports_error() {
    let (_, stderr, code) = run_arg_with_file("/no/such/file.json", "subject");

    assert_eq!(code, 1);
    assert!(stderr.contains("无法读取 JSON 文件"));
}

/// 空输入应报告用法并使用参数错误退出码.
#[test]
fn empty_input_reports_usage_error() {
    let output = Command::new(env!("CARGO_BIN_EXE_json_get"))
        .arg("")
        .output()
        .expect("执行 json_get 失败");

    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("Usage:"));
}

/// 按 JSON 内容和字段顺序校验输出, 忽略排版空白.
fn assert_json_output(stdout: &str, expected: Value) {
    let actual: Value = serde_json::from_str(stdout).expect("输出必须为合法 JSON");
    assert_eq!(actual.to_string(), expected.to_string());
}

/// 使用指定 JSON 文件执行命令, 供文件错误场景使用.
fn run_arg_with_file(file_path: &str, json_path: &str) -> (String, String, i32) {
    let input = format!("{}:{}", file_path, json_path);

    let output = Command::new(env!("CARGO_BIN_EXE_json_get"))
        .arg(&input)
        .output()
        .expect("执行 json_get 失败");

    (
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
        output.status.code().unwrap_or(-1),
    )
}
