use std::process::{Command, Output};

fn execute(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_retry-lab"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn the_gate_distinguishes_overload_from_invocation_errors() {
    for (name, code) in [
        ("base", 0),
        ("gateway", 0),
        ("sdk", 0),
        ("merged", 2),
        ("fixed", 0),
        ("unknown", 1),
    ] {
        let result = execute(&["check", name]);
        assert_eq!(result.status.code(), Some(code), "{name}");
        if name == "merged" {
            assert!(String::from_utf8(result.stdout)
                .unwrap()
                .contains("budget=9/3 FAIL"));
        }
    }
}

#[test]
fn invalid_faults_fail_closed() {
    for name in ["random", "recover:-1", "recover:256", "recover:"] {
        assert_eq!(execute(&["trace", "fixed", name]).status.code(), Some(1));
    }
}

#[test]
fn the_machine_trace_includes_attempt_numbers_and_outcomes() {
    let out = execute(&["json", "fixed", "recover:1"]);
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8(out.stdout).unwrap().trim(),
        r#"{"plan":"fixed","fault":"recover:1","id":1,"status":200,"gateway":1,"catalog":1,"calls":[{"gateway":1,"sdk":1,"status":503},{"gateway":1,"sdk":2,"status":200}]}"#
    );
}

#[test]
fn offline_replay_embeds_all_measured_trials() {
    let out = execute(&["export"]);
    assert!(out.status.success());
    let s = String::from_utf8(out.stdout).unwrap();
    assert!(!s.contains("__TRACE_DATA__"));
    assert_eq!(s.matches(r#""plan":"#).count(), 35);
}
