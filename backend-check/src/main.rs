//! Disjoint execution gates. Only the compiler runs with the Maven classpath.
use jni::{objects::JValue, InitArgsBuilder, JNIVersion, JavaVM};
use std::{env, fs, path::Path, process::Command};

const CASES: [(i64, i64, i64); 4] = [
    (0, 11, 11),
    (11, 3, 14),
    (14, 7, 21),
    (999_999_999, 1, 1_000_000_000),
];

fn compiler() -> Command {
    let cp = fs::read_to_string("target/classpath.txt").unwrap();
    let mut cmd = Command::new("java");
    cmd.args(["--enable-native-access=ALL-UNNAMED", "-cp"])
        .arg(format!("target/classes:{}", cp.trim()))
        .arg("dev.oreslang.launcher.OresMain");
    cmd
}

fn direct(dir: &Path) {
    let source = include_str!("../counter.atto");
    let input = dir.join("counter.atto");
    let output = dir.join("AttoDurableCounterV1.java");
    let emit = || compiler().arg("--durable-counter-actor-v1").arg(&input)
        .arg("-o").arg(&output).output().unwrap();
    fs::write(&input, source.replace("s.count +", "self.count +")).unwrap();
    let denied = emit();
    assert!(!denied.status.success() && !output.exists());
    assert!(String::from_utf8_lossy(&denied.stderr).contains("E_SEALED"));
    fs::write(&input, source).unwrap();
    let valid = emit();
    assert!(valid.status.success(), "{}", String::from_utf8_lossy(&valid.stderr));
    assert!(Command::new("javac").args(["-proc:none", "-Xlint:all", "-Werror", "-d"])
        .arg(dir).arg(&output).status().unwrap().success());
    fs::remove_file(output).unwrap();
    fs::remove_file(input).unwrap();

    // Invoke only the emitted class under -Xint, without the compiler or Truffle.
    let classpath = format!("-Djava.class.path={}", dir.display());
    let args = InitArgsBuilder::new().version(JNIVersion::V8)
        .option("-Xint").option(&classpath).build().unwrap();
    let vm = JavaVM::new(args).unwrap();
    let mut env = vm.attach_current_thread().unwrap();
    let class = env.find_class("AttoDurableCounterV1").unwrap();
    let mut apply = |state, op, delta| {
        let args = [state, op, delta].map(JValue::Long);
        env.call_static_method(&class, "transition", "(JJJ)J", &args).unwrap().j().unwrap()
    };
    for (s, d, expected) in CASES {
        assert_eq!(apply(s, 1, d), expected);
        assert_eq!(apply(expected, 2, 0), expected);
    }
    for (s, op, d) in [(0, 1, 0), (0, 2, 1), (-1, 1, 2), (1_000_000_000, 1, 1),
        (1, 1, i64::MAX), (0, 3, 1)] {
        assert_eq!(apply(s, op, d), -1);
    }
    println!("backend_java direct Counter: sealed denial, 4 updates, 4 reads, 6 denials");
}

fn graal(dir: &Path) {
    let input = dir.join("increment.atto");
    let profile = "define dimension Time; define unit Second: Time; \
        type Bounded = int where self >= 0 and self <= 1000000000; ";
    for (s, d, expected) in CASES {
        let source = format!("{profile}pub fnc main() -> int {{ return ({s} + {d}) as Bounded; }}\n");
        fs::write(&input, source).unwrap();
        let result = compiler().args(["--verify=strict", "--print-i64"]).arg(&input).output().unwrap();
        assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
        assert_eq!(String::from_utf8(result.stdout).unwrap().trim(), expected.to_string());
    }
    fs::write(&input, format!("{profile}pub fnc main() -> int {{ return 1000000001 as Bounded; }}")).unwrap();
    let denied = compiler().args(["--verify=strict", "--print-i64"]).arg(&input).output().unwrap();
    assert!(!denied.status.success() && denied.stdout.is_empty());
    let diagnostic = String::from_utf8_lossy(&denied.stderr);
    assert!(diagnostic.contains("E_VERIFY_UNPROVEN: refinement cast may fail"), "{diagnostic}");
    println!("backend_graal strict Truffle JVM: 4 scalar updates, 1 bounded denial");
}

fn main() {
    let dir = env::current_dir().unwrap().join("target/backend-output");
    fs::create_dir(&dir).unwrap();
    match env::args().nth(1).as_deref() {
        Some("java") => direct(&dir),
        Some("graal") => graal(&dir),
        _ => panic!("expected java or graal"),
    }
}
