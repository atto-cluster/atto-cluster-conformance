//! Disjoint execution gates. Java emission runs without Truffle at runtime. Graal uses its own CallTarget.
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

fn direct(dir: &Path, serve: bool) {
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
    exercise(&mut apply,serve);
    eprintln!("backend_java generated Counter with sealed access denial");
}

fn exercise(mut apply: impl FnMut(i64,i64,i64)->i64, serve: bool) {
    for (s, d, expected) in CASES {
        assert_eq!(apply(s, 1, d), expected);
        assert_eq!(apply(expected, 2, 0), expected);
    }
    for (s, op, d) in [(0, 1, 0), (0, 2, 1), (-1, 1, 2), (1_000_000_000, 1, 1),
        (1, 1, i64::MAX), (0, 3, 1)] {
        assert_eq!(apply(s, op, d), -1);
    }
    if !serve {return;}
    use std::io::{self,BufRead,Write};
    let mut state=0;
    println!("COUNTER 0");
    io::stdout().flush().unwrap();
    for line in io::stdin().lock().lines() {
        let delta=line.unwrap().parse::<i64>().unwrap();
        let next=apply(state,1,delta);
        assert!(next>state);
        state=next;
        assert_eq!(apply(state,2,0),state);
        println!("COUNTER {state}");
        io::stdout().flush().unwrap();
    }
}

fn truffle(serve:bool) {
    use jni::objects::{JObject,JString};
    let cp=fs::read_to_string("target/classpath.txt").unwrap();
    let path=format!("-Djava.class.path=target/classes:{}",cp.trim());
    let args=InitArgsBuilder::new().version(JNIVersion::V8).option(&path)
        .option("--enable-native-access=ALL-UNNAMED").build().unwrap();
    let vm=JavaVM::new(args).unwrap();
    let mut env=vm.attach_current_thread().unwrap();
    let class=env.find_class("dev/oreslang/compiler/DurableCounterTruffleV1").unwrap();
    let src=include_str!("../counter.atto");
    let invalid=env.new_string(src.replace("s.count +","self.count +")).unwrap();
    let signature="(Ljava/lang/String;)Lcom/oracle/truffle/api/CallTarget;";
    assert!(env.call_static_method(&class,"compile",signature,&[JValue::Object(&invalid)]).is_err());
    let err=env.exception_occurred().unwrap();
    env.exception_clear().unwrap();
    assert!(env.is_instance_of(&err,"java/lang/IllegalArgumentException").unwrap());
    let reason=env.call_method(&err,"getMessage","()Ljava/lang/String;",&[]).unwrap().l().unwrap();
    let text:String=env.get_string(&JString::from(reason)).unwrap().into();
    assert!(text.contains("E_SEALED"),"{text}");
    let input=env.new_string(src).unwrap();
    let turn=env.call_static_method(&class,"compile",signature,&[JValue::Object(&input)])
        .unwrap().l().unwrap();
    let root=env.call_method(&turn,"getRootNode","()Lcom/oracle/truffle/api/nodes/RootNode;",&[])
        .unwrap().l().unwrap();
    assert!(env.is_instance_of(&root,&class).unwrap());
    exercise(|s,op,d| {
        env.with_local_frame(24,|env|->jni::errors::Result<i64> {
            let values=env.new_object_array(3,"java/lang/Object",JObject::null())?;
            for (i,n) in [s,op,d].into_iter().enumerate() {
                let obj=env.call_static_method("java/lang/Long","valueOf","(J)Ljava/lang/Long;",
                    &[JValue::Long(n)])?.l()?;
                env.set_object_array_element(&values,i as i32,&obj)?;
            }
            let result=env.call_method(&turn,"call","([Ljava/lang/Object;)Ljava/lang/Object;",
                &[JValue::Object(&values)])?.l()?;
            env.call_method(result,"longValue","()J",&[])?.j()
        }).unwrap()
    },serve);
    eprintln!("backend_graal checked Counter Truffle root and sealed access denial");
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
        Some("java") => direct(&dir,false),
        Some("graal") => {graal(&dir);truffle(false);}
        Some("java-worker") => direct(&dir,true),
        Some("graal-worker") => truffle(true),
        _ => panic!("expected java or graal"),
    }
}
