//! Load the compiler-emitted .NET assembly as-is. Only the compiler
//! executable is NativeAOT. The generated guest here runs under CoreCLR.
use super::*;
use std::ffi::{CString,c_char,c_void};

type Initialize=unsafe extern "C" fn(*const c_char,*const c_char,i32,*const *const c_char,
    *const *const c_char,*mut *mut c_void,*mut u32)->i32;
type Delegate=unsafe extern "C" fn(*mut c_void,u32,*const c_char,*const c_char,*const c_char,
    *mut *mut c_void)->i32;
type Shutdown=unsafe extern "C" fn(*mut c_void,u32)->i32;

pub fn run(dir:&Path) {
    fs::write(dir.join("Counter.csproj"),include_bytes!("../Counter.csproj")).unwrap();
    let build=Command::new("dotnet").current_dir(dir)
        .args(["build","Counter.csproj","-c","Release","-o","out","--nologo"]).output().unwrap();
    assert!(build.status.success(),"{}",String::from_utf8_lossy(&build.stdout));
    let list=Command::new("dotnet").arg("--list-runtimes").output().unwrap();
    assert!(list.status.success());
    let runtimes=String::from_utf8(list.stdout).unwrap();
    let (version,path)=runtimes.lines().filter_map(|line|line.strip_prefix("Microsoft.NETCore.App "))
        .filter(|s|s.starts_with("10.")).last().unwrap().split_once(" [").unwrap();
    let framework=Path::new(path.strip_suffix(']').unwrap()).join(version);
    let mut tpa=fs::read_dir(&framework).unwrap().map(|entry|entry.unwrap().path())
        .filter(|p|p.extension().is_some_and(|s|s=="dll")).collect::<Vec<_>>();
    let out=dir.join("out");
    let guest=out.join("Counter.dll");
    assert!(guest.is_file());
    tpa.push(guest);
    let tpa=env::join_paths(tpa).unwrap();
    let keys=[c"TRUSTED_PLATFORM_ASSEMBLIES".as_ptr(),c"APP_PATHS".as_ptr()];
    let tpa=CString::new(tpa.to_str().unwrap()).unwrap();
    let path=CString::new(out.to_str().unwrap()).unwrap();
    let values=[tpa.as_ptr(),path.as_ptr()];
    let exe=CString::new(env::current_exe().unwrap().to_str().unwrap()).unwrap();
    // Linux x86-64 CoreCLR hosting ABI. All strings live beyond the
    // initialization call. Invoke only the known static long(long,long,long)
    // transition emitted for this fixture, before shutting down its domain.
    unsafe {
        let lib=Library::new(framework.join("libcoreclr.so")).unwrap();
        let init=lib.get::<Initialize>(b"coreclr_initialize\0").unwrap();
        let delegate=lib.get::<Delegate>(b"coreclr_create_delegate\0").unwrap();
        let shutdown=lib.get::<Shutdown>(b"coreclr_shutdown\0").unwrap();
        let mut host=std::ptr::null_mut();
        let mut domain=0;
        assert_eq!(init(exe.as_ptr(),c"Counter".as_ptr(),2,keys.as_ptr(),values.as_ptr(),
            &mut host,&mut domain),0);
        assert!(!host.is_null());
        let mut callback=std::ptr::null_mut();
        assert_eq!(delegate(host,domain,c"Counter".as_ptr(),c"AttoDurableCounterV1".as_ptr(),
            c"Transition".as_ptr(),&mut callback),0);
        assert!(!callback.is_null());
        let turn=std::mem::transmute::<*mut c_void,Transition>(callback);
        exercise("net",|s,o,d|turn(s,o,d));
        assert_eq!(shutdown(host,domain),0);
        // CoreCLR remains process-global after domain shutdown.
        std::mem::forget(lib);
    }
}
