use antigravity_region_fix::{
    engine::{self, Kind, State},
    format::{executable_images, Arch},
};
use std::fs;

fn hex(s: &str) -> Vec<u8> {
    s.split_ascii_whitespace()
        .map(|b| u8::from_str_radix(b, 16).unwrap())
        .collect()
}
fn cli_x64() -> Vec<u8> {
    hex("48 85 c0 0f 84 0d 02 00 00 80 78 08 00 0f 85 03 02 00 00 e8 68 f1 fd ff 48 89 84 24 80 00 00 00 48 89 5c 24 50 48 89 4c 24 70")
}
fn cli_x64_134() -> Vec<u8> {
    // Linux x64 CLI 1.3.4, ServerBackend.handleAuthResult.func1.
    hex("48 85 c0 0f 84 18 02 00 00 80 78 08 00 0f 85 0e 02 00 00 e8 28 3e fd ff 48 89 84 24 d8 00 00 00 48 89 9c 24 e0 00 00 00 48 89 8c 24 e8 00 00 00 48 89 bc 24 f0 00 00 00")
}
fn cli_x64_140() -> Vec<u8> {
    // Linux x64 CLI 1.4.0, ServerBackend.handleAuthResult.func1.
    hex("48 85 c0 0f 85 54 03 00 00 48 85 c9 0f 84 1e 02 00 00 80 79 08 00 0f 85 14 02 00 00 48 89 c8 90 e8 1b db fc ff 48 89 84 24 e0 00 00 00 48 89 9c 24 e8 00 00 00 48 89 8c 24 f0 00 00 00 48 89 bc 24 f8 00 00 00")
}
fn cli_x64_1530() -> Vec<u8> {
    // Linux x64 CLI 1.5.30, ServerBackend.handleAuthResult.func1.
    hex("48 85 c0 0f 85 7e 03 00 00 48 85 c9 0f 84 d0 01 00 00 80 79 08 00 0f 85 c6 01 00 00 48 89 c8 e8 fa 3d fa ff 48 8b 0c 24 48 89 8c 24 a8 00 00 00 48 8b 4c 24 08 48 89 4c 24 60")
}
fn cli_x64_160() -> Vec<u8> {
    // Linux x64 CLI 1.6.0, ServerBackend.handleAuthResult.func1.
    hex("48 85 c0 0f 85 72 03 00 00 48 85 c9 0f 84 d0 01 00 00 80 79 08 00 0f 85 c6 01 00 00 48 89 c8 e8 da 49 f9 ff 48 8b 0c 24 48 89 8c 24 a0 00 00 00 48 8b 4c 24 08 48 89 4c 24 60")
}
fn cli_arm() -> Vec<u8> {
    hex("e1 18 00 b5 c0 0d 00 b4 01 20 40 39 81 0d 00 37 be 94 ff 97 e0 4b 00 f9 e1 33 00 f9 e2 43 00 f9")
}
fn elf(code: &[u8], machine: u16) -> Vec<u8> {
    let mut b = vec![0; 512 + code.len()];
    b[..6].copy_from_slice(b"\x7fELF\x02\x01");
    b[18..20].copy_from_slice(&machine.to_le_bytes());
    b[32..40].copy_from_slice(&64u64.to_le_bytes());
    b[54..56].copy_from_slice(&56u16.to_le_bytes());
    b[56..58].copy_from_slice(&1u16.to_le_bytes());
    b[64..68].copy_from_slice(&1u32.to_le_bytes());
    b[68..72].copy_from_slice(&1u32.to_le_bytes());
    b[72..80].copy_from_slice(&512u64.to_le_bytes());
    b[96..104].copy_from_slice(&(code.len() as u64).to_le_bytes());
    b[512..].copy_from_slice(code);
    b
}
fn pe(code: &[u8], machine: u16) -> Vec<u8> {
    let mut b = vec![0; 1024];
    b[..2].copy_from_slice(b"MZ");
    b[60..64].copy_from_slice(&128u32.to_le_bytes());
    b[128..132].copy_from_slice(b"PE\0\0");
    b[132..134].copy_from_slice(&machine.to_le_bytes());
    b[134..136].copy_from_slice(&1u16.to_le_bytes());
    b[168..172].copy_from_slice(&(code.len() as u32).to_le_bytes());
    b[172..176].copy_from_slice(&512u32.to_le_bytes());
    b[188..192].copy_from_slice(&0x60000020u32.to_le_bytes());
    b[512..512 + code.len()].copy_from_slice(code);
    b
}
fn macho(code: &[u8], cpu: u32) -> Vec<u8> {
    let mut b = vec![0; 1024];
    b[..4].copy_from_slice(b"\xcf\xfa\xed\xfe");
    b[4..8].copy_from_slice(&cpu.to_le_bytes());
    b[16..20].copy_from_slice(&1u32.to_le_bytes());
    b[20..24].copy_from_slice(&152u32.to_le_bytes());
    b[32..36].copy_from_slice(&0x19u32.to_le_bytes());
    b[36..40].copy_from_slice(&152u32.to_le_bytes());
    b[96..100].copy_from_slice(&1u32.to_le_bytes());
    b[104..110].copy_from_slice(b"__text");
    b[120..126].copy_from_slice(b"__TEXT");
    b[144..152].copy_from_slice(&(code.len() as u64).to_le_bytes());
    b[152..156].copy_from_slice(&512u32.to_le_bytes());
    b[168..172].copy_from_slice(&0x80000400u32.to_le_bytes());
    b[512..512 + code.len()].copy_from_slice(code);
    b
}
fn fat(a: &[u8], b: &[u8]) -> Vec<u8> {
    let mut out = vec![0; 256 + a.len() + b.len()];
    out[..4].copy_from_slice(b"\xca\xfe\xba\xbe");
    out[4..8].copy_from_slice(&2u32.to_be_bytes());
    for (i, (slice, offset, cpu)) in [(a, 256, 0x01000007u32), (b, 256 + a.len(), 0x0100000cu32)]
        .into_iter()
        .enumerate()
    {
        let p = 8 + i * 20;
        out[p..p + 4].copy_from_slice(&cpu.to_be_bytes());
        out[p + 8..p + 12].copy_from_slice(&(offset as u32).to_be_bytes());
        out[p + 12..p + 16].copy_from_slice(&(slice.len() as u32).to_be_bytes());
        out[offset..offset + slice.len()].copy_from_slice(slice);
    }
    out
}
#[test]
fn all_supported_formats_and_architectures() {
    for (code, machine, cpu) in [
        (cli_x64(), 0x3e, 0x01000007),
        (cli_x64_134(), 0x3e, 0x01000007),
        (cli_x64_140(), 0x3e, 0x01000007),
        (cli_x64_1530(), 0x3e, 0x01000007),
        (cli_x64_160(), 0x3e, 0x01000007),
        (cli_arm(), 0xb7, 0x0100000c),
    ] {
        for data in [
            elf(&code, machine),
            pe(&code, if machine == 0x3e { 0x8664 } else { 0xaa64 }),
            macho(&code, cpu),
        ] {
            assert_eq!(
                engine::inspect(&data, Kind::Cli).unwrap().state,
                State::Original
            );
            let patched = engine::patched_bytes(&data, Kind::Cli).unwrap();
            assert_eq!(
                engine::inspect(&patched, Kind::Cli).unwrap().state,
                State::Patched
            );
        }
    }
}
#[test]
fn universal_macho_patches_both_slices() {
    let data = fat(
        &macho(&cli_x64(), 0x01000007),
        &macho(&cli_arm(), 0x0100000c),
    );
    let images = executable_images(&data).unwrap();
    assert_eq!(images[0].arch, Arch::X64);
    assert_eq!(images[1].arch, Arch::Arm64);
    let patched = engine::patched_bytes(&data, Kind::Cli).unwrap();
    assert_eq!(
        engine::inspect(&patched, Kind::Cli).unwrap().state,
        State::Patched
    );
}
#[test]
fn universal_mixed_state_is_rejected() {
    let a = engine::patched_bytes(&macho(&cli_x64(), 0x01000007), Kind::Cli).unwrap();
    assert!(engine::inspect(&fat(&a, &macho(&cli_arm(), 0x0100000c)), Kind::Cli).is_err());
}
#[test]
fn duplicate_and_mixed_signatures_are_rejected() {
    let variants = [
        cli_x64(),
        cli_x64_134(),
        cli_x64_140(),
        cli_x64_1530(),
        cli_x64_160(),
    ];
    for first in &variants {
        for second in &variants {
            for patched in [false, true] {
                let mut code = first.clone();
                if patched {
                    let second = engine::patched_bytes(&elf(second, 0x3e), Kind::Cli).unwrap();
                    code.extend(&second[512..]);
                } else {
                    code.extend(second);
                }
                assert!(engine::inspect(&elf(&code, 0x3e), Kind::Cli).is_err());
            }
        }
    }
}
#[test]
fn cli_134_changes_only_the_eligibility_comparison() {
    let original = elf(&cli_x64_134(), 0x3e);
    let mut expected = original.clone();
    expected[521..525].copy_from_slice(&hex("48 85 c0 90"));
    assert_eq!(
        engine::patched_bytes(&original, Kind::Cli).unwrap(),
        expected
    );
    assert_eq!(
        engine::inspect(&expected, Kind::Cli).unwrap().state,
        State::Patched
    );
    // A nearby eligibility comparison with different return-value stores is
    // not sufficient evidence to patch an unknown function.
    let mut unknown = cli_x64_134();
    unknown[36] = 0xe1;
    assert!(engine::inspect(&elf(&unknown, 0x3e), Kind::Cli).is_err());
}

#[test]
fn cli_134_patch_restore_preserves_the_original() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("agy");
    let original = elf(&cli_x64_134(), 0x3e);
    fs::write(&path, &original).unwrap();
    assert!(engine::change(&path, Kind::Cli, false).unwrap());
    assert!(!engine::change(&path, Kind::Cli, false).unwrap());
    assert_eq!(
        fs::read(engine::sidecar(&path, ".agybak")).unwrap(),
        original
    );
    assert!(engine::change(&path, Kind::Cli, true).unwrap());
    assert_eq!(fs::read(&path).unwrap(), original);
}
#[test]
fn cli_140_changes_only_the_eligibility_comparison() {
    let original = elf(&cli_x64_140(), 0x3e);
    let mut expected = original.clone();
    expected[530..534].copy_from_slice(&hex("48 85 c9 90"));
    assert_eq!(
        engine::patched_bytes(&original, Kind::Cli).unwrap(),
        expected
    );
    assert_eq!(
        engine::inspect(&expected, Kind::Cli).unwrap().state,
        State::Patched
    );
    // Require the error guard, the nil-result guard, the result register and
    // the surrounding return-value stores, not just any eligibility compare.
    for offset in [4, 12, 19, 30, 41] {
        let mut unknown = cli_x64_140();
        unknown[offset] ^= 1;
        assert!(engine::inspect(&elf(&unknown, 0x3e), Kind::Cli).is_err());
    }
}

#[test]
fn cli_140_patch_restore_preserves_the_original() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("agy");
    let original = elf(&cli_x64_140(), 0x3e);
    fs::write(&path, &original).unwrap();
    assert!(engine::change(&path, Kind::Cli, false).unwrap());
    assert!(!engine::change(&path, Kind::Cli, false).unwrap());
    assert_eq!(
        fs::read(engine::sidecar(&path, ".agybak")).unwrap(),
        original
    );
    assert!(engine::change(&path, Kind::Cli, true).unwrap());
    assert_eq!(fs::read(&path).unwrap(), original);
}

#[test]
fn cli_1530_distinguishes_auth_result_from_consumer_plan() {
    // checkConsumerPlanEligibility has the same guards and comparison.
    let consumer = hex("48 85 c0 0f 85 fc 02 00 00 48 85 c9 0f 84 eb 02 00 00 80 79 08 00 0f 85 e1 02 00 00 48 8b 94 24 78 01 00 00 48 8b 02 ff d0 84 c0 0f 85 96 02 00 00 48 8b 84 24 88 00 00 00 e8 62 2a fb ff");
    assert!(engine::inspect(&elf(&consumer, 0x3e), Kind::Cli).is_err());
    let offset = 512 + consumer.len() + 18;
    let original = elf(&[consumer, cli_x64_1530()].concat(), 0x3e);
    let mut expected = original.clone();
    expected[offset..offset + 4].copy_from_slice(&hex("48 85 c9 90"));
    assert_eq!(
        engine::patched_bytes(&original, Kind::Cli).unwrap(),
        expected
    );
    for index in [4, 12, 19, 30, 31, 44, 57] {
        let mut unknown = cli_x64_1530();
        unknown[index] ^= 1;
        assert!(engine::inspect(&elf(&unknown, 0x3e), Kind::Cli).is_err());
    }
}

#[test]
fn cli_16_accepts_only_known_stack_slots_before_and_after_patching() {
    let mut cli_166 = cli_x64_160();
    // Only the relative call displacement changed in this sequence in 1.6.6.
    cli_166[32..36].copy_from_slice(&hex("1a e2 f8 ff"));
    for code in [cli_x64_160(), cli_166] {
        let original = elf(&code, 0x3e);
        let mut expected = original.clone();
        expected[530..534].copy_from_slice(&hex("48 85 c9 90"));
        assert_eq!(
            engine::patched_bytes(&original, Kind::Cli).unwrap(),
            expected
        );
        for mut data in [original, expected] {
            for slot in [0x98, 0xa1, 0xb0] {
                data[512 + 44] = slot;
                assert!(engine::inspect(&data, Kind::Cli).is_err());
            }
        }
    }
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn cli_140_native_gate_preserves_error_and_nil_paths() {
    use std::process::Command;
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("gate.rs");
    let executable = dir.path().join("agy");
    // Execute the new gate with synthetic auth results, without a service
    // connection. Force long jumps to retain the real instruction encoding.
    fs::write(
        &source,
        r#"
use std::arch::global_asm;
global_asm!(r"
.text
.global eligibility_probe
.type eligibility_probe,@function
eligibility_probe:
    sub rsp, 0x108
    mov rax, rdi
    mov rcx, rsi
    test rax, rax
    .byte 0x0f, 0x85
    .long 2f - . - 4
    test rcx, rcx
    .byte 0x0f, 0x84
    .long 3f - . - 4
    cmp byte ptr [rcx+8], 0
    .byte 0x0f, 0x85
    .long 3f - . - 4
    mov rax, rcx
    nop
    call 5f
    mov [rsp+0xe0], rax
    mov [rsp+0xe8], rbx
    mov [rsp+0xf0], rcx
    mov [rsp+0xf8], rdi
    mov eax, 1
    jmp 4f
2:
    mov eax, 2
    jmp 4f
3:
    xor eax, eax
4:
    add rsp, 0x108
    ret
5:
    ret
");
unsafe extern "C" { fn eligibility_probe(error: usize, result: *const u8) -> u32; }
fn main() {
    let eligible = [1u8; 9];
    let ineligible = [0u8; 9];
    let cases = [
        (0, std::ptr::null()),
        (0, eligible.as_ptr()),
        (0, ineligible.as_ptr()),
        (1, std::ptr::null()),
        (1, ineligible.as_ptr()),
    ];
    let results = cases.map(|(error, result)| unsafe { eligibility_probe(error, result) });
    println!("{results:?}");
}
"#,
    )
    .unwrap();
    let compiled = Command::new("rustc")
        .arg(&source)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let original = Command::new(&executable).output().unwrap();
    assert!(original.status.success());
    assert_eq!(original.stdout, b"[0, 0, 1, 2, 2]\n");
    let patched = Command::new(env!("CARGO_BIN_EXE_pagy"))
        .env("PAGY_AGY", &executable)
        .env("PAGY_STATE_DIR", dir.path().join("state"))
        .output()
        .unwrap();
    assert!(
        patched.status.success(),
        "{}",
        String::from_utf8_lossy(&patched.stderr)
    );
    assert_eq!(patched.stdout, b"[0, 0, 0, 2, 2]\n");
}
#[test]
fn data_section_matches_are_ignored() {
    let mut data = pe(&cli_x64(), 0x8664);
    data[768..768 + cli_x64().len()].copy_from_slice(&cli_x64());
    assert_eq!(
        engine::inspect(&data, Kind::Cli).unwrap().state,
        State::Original
    );
}
#[test]
fn wrong_arm_registers_are_rejected() {
    let mut code = cli_arm();
    code[0] = 0xe2;
    assert!(engine::inspect(&elf(&code, 0xb7), Kind::Cli).is_err());
}
#[test]
fn architecture_mismatch_is_rejected() {
    assert!(engine::inspect(&elf(&cli_x64(), 0xb7), Kind::Cli).is_err());
}
#[test]
fn hub_variants() {
    for (code, machine) in [
        (
            hex("80 78 08 00 74 3e 48 8b 4c 24 78 48 89 48 40 48 8b 8c 24 80 00 00 00 48 89 48 48"),
            0x3e,
        ),
        (hex("80 78 08 00 74 3e 48 8b 4c 24 78 48 89 48 60"), 0x3e),
        (
            hex("03 20 40 39 c3 01 00 36 e3 03 40 f9 e4 13 48 a9 03 10 06 a9"),
            0xb7,
        ),
        (hex("03 20 40 39 a3 01 00 36 e3 13 48 a9 03 10 06 a9"), 0xb7),
    ] {
        let data = elf(&code, machine);
        assert_eq!(
            engine::inspect(&engine::patched_bytes(&data, Kind::App).unwrap(), Kind::App)
                .unwrap()
                .state,
            State::Patched
        );
    }
}
#[test]
fn ide_requires_unique_gate() {
    let original = b"before;resetIsTierGCPTos(),this._productService.isGoogleInternal;after";
    assert!(engine::patched_bytes(
        &[original.as_slice(), original.as_slice()].concat(),
        Kind::Ide
    )
    .is_err());
    let patched = engine::patched_bytes(original, Kind::Ide).unwrap();
    assert_eq!(patched, b"before;resetIsTierGCPTos(),true;after");
}
#[test]
fn truncated_executables_never_panic() {
    let data = elf(&cli_x64(), 0x3e);
    for length in 0..data.len() {
        assert!(engine::inspect(&data[..length], Kind::Cli).is_err());
    }
}
#[test]
fn ide_patch_restore_and_backup_verification() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("app/resources/app/out/main.js");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let original = b"resetIsTierGCPTos(),this.product.isGoogleInternal";
    fs::write(&path, original).unwrap();
    engine::change(&path, Kind::Ide, false).unwrap();
    assert!(!engine::change(&path, Kind::Ide, false).unwrap());
    engine::change(&path, Kind::Ide, true).unwrap();
    assert_eq!(fs::read(&path).unwrap(), original);
}
#[test]
fn tampered_backup_is_not_restored() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("app/resources/app/out/main.js");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, b"resetIsTierGCPTos(),this.product.isGoogleInternal").unwrap();
    engine::change(&path, Kind::Ide, false).unwrap();
    let patched = fs::read(&path).unwrap();
    fs::write(
        engine::sidecar(&path, ".agybak"),
        b"different;resetIsTierGCPTos(),this.product.isGoogleInternal",
    )
    .unwrap();
    assert!(engine::change(&path, Kind::Ide, true).is_err());
    assert_eq!(fs::read(&path).unwrap(), patched);
}
#[test]
fn failed_record_write_rolls_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("app/resources/app/out/main.js");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let original = b"resetIsTierGCPTos(),this.product.isGoogleInternal";
    fs::write(&path, original).unwrap();
    fs::create_dir(engine::sidecar(&path, ".pagy.json")).unwrap();
    assert!(engine::change(&path, Kind::Ide, false).is_err());
    assert_eq!(fs::read(&path).unwrap(), original);
}
#[test]
fn unknown_file_is_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("unknown");
    fs::write(&path, b"unknown").unwrap();
    assert!(engine::change(&path, Kind::Cli, false).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"unknown");
    assert!(!engine::sidecar(&path, ".agybak").exists());
}

#[cfg(not(target_os = "macos"))]
#[test]
fn pagy_detects_update_and_lock_contention() {
    use fs2::FileExt;
    use std::process::Command;
    let dir = tempfile::tempdir().unwrap();
    let path = dir
        .path()
        .join(if cfg!(windows) { "agy.exe" } else { "agy" });
    let original = elf(&cli_x64(), 0x3e);
    fs::write(&path, &original).unwrap();
    let state = dir.path().join("state");
    fs::create_dir(&state).unwrap();
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_pagy"))
            .arg("--help")
            .env("PAGY_AGY", &path)
            .env("PAGY_STATE_DIR", &state)
            .output()
            .unwrap()
    };
    let lock = fs::File::create(state.join("patch.lock")).unwrap();
    FileExt::lock_exclusive(&lock).unwrap();
    assert!(!run().status.success());
    assert_eq!(fs::read(&path).unwrap(), original);
    drop(lock);
    let first = run();
    assert!(!first.status.success());
    assert_eq!(
        engine::inspect(&fs::read(&path).unwrap(), Kind::Cli)
            .unwrap()
            .state,
        State::Patched
    );
    assert!(String::from_utf8_lossy(&first.stderr).contains("patch applied"));
    assert!(!String::from_utf8_lossy(&run().stderr).contains("patch applied"));
    let mut updated = original;
    updated[256] = 42;
    fs::write(&path, &updated).unwrap();
    let second = run();
    assert!(String::from_utf8_lossy(&second.stderr).contains("patch applied"));
    assert_eq!(
        fs::read(engine::sidecar(&path, ".agybak")).unwrap(),
        updated
    );
}

#[test]
fn native_wrapper_preserves_arguments_streams_and_exit_status() {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("probe.rs");
    let executable = dir
        .path()
        .join(if cfg!(windows) { "probe.exe" } else { "probe" });
    let bytes = if cfg!(target_arch = "aarch64") {
        cli_arm()
    } else {
        cli_x64()
    };
    let assembly = format!(
        ".byte {}",
        bytes
            .iter()
            .map(|b| format!("0x{b:02x}"))
            .collect::<Vec<_>>()
            .join(",")
    );
    let code = r#"
use std::{io::Read,ffi::OsStr};
#[inline(never)]
fn gate() -> ! { unsafe { std::arch::asm!("ASSEMBLY", options(noreturn)) } }
fn encode(value: &OsStr) -> String {
    #[cfg(unix)] let bytes = { use std::os::unix::ffi::OsStrExt; value.as_bytes().to_vec() };
    #[cfg(windows)] let bytes = value.to_string_lossy().as_bytes().to_vec();
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn main() {
    std::hint::black_box(gate as fn() -> !);
    for arg in std::env::args_os().skip(1) { println!("{}", encode(&arg)); }
    println!("cwd:{}",encode(std::env::current_dir().unwrap().as_os_str()));
    println!("env:{}",std::env::var("PAGY_TEST_MARKER").unwrap());
    println!("unified:{}",std::env::var("AGY_UNIFIED_LOGIN").unwrap_or_default());
    for key in ["HTTPS_PROXY", "HTTP_PROXY", "ALL_PROXY", "https_proxy", "http_proxy", "all_proxy", "NO_PROXY", "no_proxy"] {
        println!("proxy:{key}={}",std::env::var(key).unwrap_or_default());
    }
    let mut input=String::new(); std::io::stdin().read_to_string(&mut input).unwrap();
    println!("stdin:{}",encode(OsStr::new(&input))); eprintln!("probe-stderr"); std::process::exit(19);
}
"#.replace("ASSEMBLY",&assembly);
    fs::write(&source, code).unwrap();
    let compile = Command::new("rustc")
        .arg(&source)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(
        compile.status.success(),
        "{}",
        String::from_utf8_lossy(&compile.stderr)
    );
    let args: Vec<std::ffi::OsString> = vec![
        "--help",
        "--",
        "",
        "a b",
        "русский",
        "\"quoted\"",
        "$HOME",
        "first\nsecond",
    ]
    .into_iter()
    .map(Into::into)
    .collect();
    #[cfg(unix)]
    let args = {
        use std::os::unix::ffi::OsStringExt;
        let mut args = args;
        args.push(std::ffi::OsString::from_vec(vec![0xff, 0xfe]));
        args
    };
    let run = |program: &std::path::Path| {
        let mut child = Command::new(program)
            .args(&args)
            .env("PAGY_AGY", &executable)
            .env("PAGY_STATE_DIR", dir.path().join("state"))
            .env("PAGY_TEST_MARKER", "value")
            .current_dir(dir.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(b"stdin-value")
            .unwrap();
        child.wait_with_output().unwrap()
    };
    let first = run(std::path::Path::new(env!("CARGO_BIN_EXE_pagy")));
    assert_eq!(
        first.status.code(),
        Some(19),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let wrapped = run(std::path::Path::new(env!("CARGO_BIN_EXE_pagy")));
    let direct = run(&executable);
    assert_eq!(wrapped.status.code(), direct.status.code());
    assert_eq!(wrapped.stdout, direct.stdout);
    assert_eq!(wrapped.stderr, direct.stderr);

    let wrapper = env!("CARGO_BIN_EXE_pagy");
    let proxy = "socks5://test:password@127.0.0.1:1080";
    let encoded_args = |args: &[&str]| {
        args.iter()
            .map(|s| {
                s.as_bytes()
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
            + "\ncwd:"
    };
    let login_probe = |args: &[&str]| {
        let output = Command::new(wrapper)
            .args(args)
            .env("PAGY_AGY", &executable)
            .env("PAGY_STATE_DIR", dir.path().join("state"))
            .env("PAGY_TEST_MARKER", "value")
            .env("AGY_UNIFIED_LOGIN", "true")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(19));
        String::from_utf8(output.stdout).unwrap()
    };
    let legacy = login_probe(&["--proxy", proxy, "--legacy-login", "models"]);
    assert!(legacy.contains("unified:false\n"));
    assert!(legacy.contains(&format!("proxy:HTTPS_PROXY={proxy}\n")));
    assert!(legacy.starts_with(&encoded_args(&["--no-server", "models"])));
    let literal = login_probe(&["--", "--legacy-login"]);
    assert!(literal.contains("unified:true\n"));
    assert!(literal.starts_with(&encoded_args(&["--", "--legacy-login"])));
    for options in [
        vec!["--proxy", proxy],
        vec!["--proxy=socks5://test:password@127.0.0.1:1080"],
    ] {
        let output = Command::new(wrapper)
            .args(options)
            .args(["--model", "example", "--", "--proxy", "literal"])
            .env("PAGY_AGY", &executable)
            .env("PAGY_STATE_DIR", dir.path().join("state"))
            .env("PAGY_TEST_MARKER", "value")
            .env("HTTPS_PROXY", "http://inherited.invalid:8080")
            .env("NO_PROXY", "*")
            .env("no_proxy", "*")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(19));
        let stdout = String::from_utf8(output.stdout).unwrap();
        for key in [
            "HTTPS_PROXY",
            "HTTP_PROXY",
            "ALL_PROXY",
            "https_proxy",
            "http_proxy",
            "all_proxy",
        ] {
            assert!(stdout.contains(&format!("proxy:{key}={proxy}\n")));
        }
        assert!(stdout.contains("proxy:NO_PROXY=\n"));
        assert!(stdout.contains("proxy:no_proxy=\n"));
        assert!(stdout.starts_with(&encoded_args(&[
            "--model", "example", "--", "--proxy", "literal"
        ])));
    }
    for options in [
        vec!["--proxy"],
        vec!["--proxy="],
        vec!["--proxy", "ftp://test:secret@host"],
    ] {
        let output = Command::new(wrapper).args(options).output().unwrap();
        assert_eq!(output.status.code(), Some(1));
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.contains("proxy"));
        assert!(!stderr.contains("secret"));
    }
    let settings = serde_json::json!({
        "cli":{"executable":executable,"enabled":true,"proxy":proxy},
        "legacy_login":true,
        "app":{"executable":executable,"enabled":true,"proxy":"socks5h://localhost:6789"},
        "ide":{"executable":executable,"enabled":false,"proxy":"https://ignored:1234"}
    });
    let config_file = dir.path().join("state/panel.json");
    fs::write(&config_file, settings.to_string()).unwrap();
    let panel = env!("CARGO_BIN_EXE_ppagy");
    let probe = |program: &str, options: &[&str]| {
        let output = Command::new(program)
            .args(options)
            .env_remove("PAGY_AGY")
            .env("PAGY_STATE_DIR", dir.path().join("state"))
            .env("PAGY_TEST_MARKER", "test")
            .env("HTTPS_PROXY", "inherited")
            .env("AGY_UNIFIED_LOGIN", "true")
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(19),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    };
    let cli = probe(wrapper, &["models"]);
    assert!(cli.starts_with(&encoded_args(&["--no-server", "models"])));
    assert!(cli.contains("unified:false\n"));
    assert!(cli.contains(&format!("proxy:HTTPS_PROXY={proxy}\n")));
    let override_url = probe(
        panel,
        &["cli", "--proxy=http://other:1000", "--no-server", "models"],
    );
    assert!(override_url.contains("proxy:HTTPS_PROXY=http://other:1000\n"));
    assert!(override_url.starts_with(&encoded_args(&["--no-server", "models"])));
    assert_eq!(cli, probe(wrapper, &["models"]));
    let app = probe(panel, &["app", "file with spaces"]);
    assert!(app.starts_with(&encoded_args(&[
        "--proxy-server=socks5://localhost:6789",
        "file with spaces"
    ])));
    assert!(app.contains("proxy:HTTPS_PROXY=socks5h://localhost:6789\n"));
    assert!(app.contains("proxy:NO_PROXY=localhost,127.0.0.1,::1\n"));
    assert!(app.contains("proxy:no_proxy=localhost,127.0.0.1,::1\n"));
    assert!(!app.contains("password"));
    assert!(app.contains("unified:true\n")); // Existing CLI preference stays CLI-only.
    let once = probe(panel, &["desktop", "--legacy-login", "file with spaces"]);
    assert_eq!(once, app.replace("unified:true", "unified:false"));
    let literal = probe(panel, &["app", "--", "--legacy-login"]);
    assert!(literal.starts_with(&encoded_args(&[
        "--proxy-server=socks5://localhost:6789",
        "--",
        "--legacy-login"
    ])));
    assert!(literal.contains("unified:true\n"));
    assert_eq!(
        fs::read_to_string(&config_file).unwrap(),
        settings.to_string()
    );
    let ide = probe(panel, &["ide", "--new-window"]);
    assert!(ide.starts_with(&encoded_args(&["--new-window"])));
    assert!(ide.contains("proxy:HTTPS_PROXY=inherited\n"));
    let mut authenticated = settings;
    authenticated["app_legacy_login"] = true.into();
    authenticated["legacy_login"] = false.into();
    for kind in ["app", "ide"] {
        authenticated[kind]["proxy"] = proxy.into();
        authenticated[kind]["enabled"] = true.into();
        fs::write(&config_file, authenticated.to_string()).unwrap();
        let launch = probe(panel, &[kind, "--new-window"]);
        assert!(launch.contains(if kind == "app" {
            "unified:false\n"
        } else {
            "unified:true\n"
        }));
        let local = launch
            .lines()
            .find_map(|line| line.strip_prefix("proxy:HTTPS_PROXY="))
            .unwrap();
        let endpoint = local.strip_prefix("socks5://127.0.0.1:").unwrap();
        assert!(endpoint.parse::<u16>().is_ok_and(|port| port > 0));
        assert!(launch.starts_with(&encoded_args(&[
            &format!("--proxy-server={local}"),
            "--new-window"
        ])));
        assert!(launch.contains(&format!("proxy:ALL_PROXY={local}\n")));
        assert!(launch.contains("proxy:NO_PROXY=localhost,127.0.0.1,::1\n"));
        assert!(!launch.contains("password"));
    }
    assert!(probe(wrapper, &["models"]).contains("unified:true\n"));
    let show = Command::new(panel)
        .arg("show")
        .env("PAGY_STATE_DIR", dir.path().join("state"))
        .output()
        .unwrap();
    assert!(show.status.success());
    let profiles = String::from_utf8(show.stdout).unwrap();
    assert!(!profiles.contains("password"));
    assert!(profiles.contains("○ Legacy login · CLI"));
    assert!(profiles.contains("● Legacy login · Desktop"));
    fs::write(config_file, r#"{"cli":{"enabled":"mypassword"}}"#).unwrap();
    let broken = Command::new(wrapper)
        .env("PAGY_STATE_DIR", dir.path().join("state"))
        .output()
        .unwrap();
    assert_eq!(broken.status.code(), Some(1));
    assert!(!String::from_utf8(broken.stderr)
        .unwrap()
        .contains("mypassword"));
}

#[test]
fn native_installer_is_reversible_and_rejects_unrelated_commands() {
    use std::process::Command;
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin with spaces");
    let command = env!("CARGO_BIN_EXE_antigravity-region-fix");
    let run = |args: &[&std::ffi::OsStr]| {
        Command::new(command)
            .args(args)
            .env("PAGY_STATE_DIR", dir.path().join("state"))
            .output()
            .unwrap()
    };
    let installed = run(&["install".as_ref(), "--bin-dir".as_ref(), bin.as_os_str()]);
    assert!(
        installed.status.success(),
        "{}",
        String::from_utf8_lossy(&installed.stderr)
    );
    assert!(bin
        .join(format!("pagy{}", std::env::consts::EXE_SUFFIX))
        .is_file());
    assert!(
        run(&["install".as_ref(), "--bin-dir".as_ref(), bin.as_os_str()])
            .status
            .success()
    );
    let panel = bin.join(format!("ppagy{}", std::env::consts::EXE_SUFFIX));
    assert!(panel.is_file());
    let removed = run(&["uninstall".as_ref()]);
    assert!(!panel.exists());
    assert!(
        removed.status.success(),
        "{}",
        String::from_utf8_lossy(&removed.stderr)
    );
    let path = bin.join(format!("pagy{}", std::env::consts::EXE_SUFFIX));
    fs::write(&path, b"unrelated command").unwrap();
    assert!(
        !run(&["install".as_ref(), "--bin-dir".as_ref(), bin.as_os_str()])
            .status
            .success()
    );
    assert_eq!(fs::read(path).unwrap(), b"unrelated command");
}

#[cfg(target_os = "linux")]
mod linux_discovery {
    use super::*;
    use std::{
        os::unix::fs::{symlink, PermissionsExt},
        path::Path,
        process::Command,
    };

    fn panel(home: &Path) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ppagy"));
        cmd.env_clear()
            .env("HOME", home)
            .env("PAGY_STATE_DIR", home.join("state"))
            .env("PATH", home.join("bin"));
        cmd
    }

    fn file(path: &Path, content: &[u8]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn executable(path: &Path) {
        file(path, b"#!/bin/sh\nprintf '%s' \"$1\"\n");
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn split_desktop_scan_and_launch() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let bin = home.join(".local/bin/antigravity");
        let root = home.join(".local/opt/Antigravity");
        let server = root.join("resources/bin/language_server");
        let original = elf(&hex("80 78 08 00 74 3e 48 8b 4c 24 78 48 89 48 60"), 0x3e);
        file(&server, &original);
        executable(&bin);
        file(&root.join("package.json"), br#"{"version":"2.0.11"}"#);
        file(
            &home
                .join(".local/share/antigravity-patched/Antigravity/resources/bin/language_server"),
            b"orphan",
        );
        let output = panel(home).args(["scan", "app"]).output().unwrap();
        assert!(output.status.success(), "{:?}", output);
        let text = String::from_utf8(output.stdout).unwrap();
        for path in [&bin, &server] {
            assert!(text.contains(path.to_str().unwrap()), "{text}");
        }
        assert!(text.contains("2.0.11"));
        assert!(!home.join("state").exists());
        assert_eq!(fs::read(&server).unwrap(), original);
        let launch = panel(home).args(["app", "hello world"]).output().unwrap();
        assert_eq!(launch.stdout, b"hello world");
    }

    #[test]
    fn current_desktop_uses_native_binary_and_packed_manifest() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let root = home.join(".local/opt/Antigravity");
        let binary = root.join("antigravity-app");
        executable(&binary);
        executable(&home.join(".local/bin/antigravity"));
        file(
            &root.join("resources/bin/language_server"),
            &elf(&[0x90; 64], 0x3e),
        );
        let manifest = br#"{"version":"2.43.1"}"#;
        let index =
            serde_json::json!({"files":{"package.json":{"offset":"3","size":manifest.len()}}})
                .to_string();
        let len = index.len() as u32;
        let padded = len.next_multiple_of(4);
        let mut bytes: Vec<_> = [4, padded + 8, padded + 4, len]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect();
        bytes.extend_from_slice(index.as_bytes());
        bytes.resize(16 + padded as usize, 0);
        bytes.extend_from_slice(b"abc");
        bytes.extend_from_slice(manifest);
        bytes.extend_from_slice(b"trailing file");
        file(&root.join("resources/app.asar"), &bytes);
        let scan = panel(home).args(["scan", "app"]).output().unwrap();
        let report = String::from_utf8(scan.stdout).unwrap();
        assert!(report.contains(binary.to_str().unwrap()), "{report}");
        assert!(report.contains("2.43.1"), "{report}");
        assert!(String::from_utf8_lossy(&scan.stderr).contains("0 matches"));
        file(
            &home.join("state/panel.json"),
            br#"{"app":{"enabled":true,"proxy":"http://127.0.0.1:8080"}}"#,
        );
        let launch = panel(home).arg("app").output().unwrap();
        assert!(launch.status.success());
        assert_eq!(launch.stdout, b"--proxy-server=http://127.0.0.1:8080");
    }

    #[test]
    fn unknown_signature_reports_path_without_changing_files_or_settings() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let root = home.join(".local/opt/Antigravity");
        let server = root.join("resources/bin/language_server");
        let unknown = elf(&[0x90; 64], 0x3e);
        file(&server, &unknown);
        executable(&home.join(".local/bin/antigravity"));
        let settings = home.join("state/panel.json");
        let config=br#"{"app":{"executable":"/missing","proxy":"socks5://u:secret@localhost:1080","enabled":true}}"#;
        file(&settings, config);
        let output = panel(home).args(["scan", "app"]).output().unwrap();
        assert!(!output.status.success());
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(text.contains(&engine::hash(&unknown)));
        assert!(text.contains(server.to_str().unwrap()));
        assert!(!text.contains("secret"));
        assert!(String::from_utf8_lossy(&output.stderr).contains("0 matches"));
        assert_eq!(fs::read(server).unwrap(), unknown);
        assert_eq!(fs::read(settings).unwrap(), config);
    }

    #[test]
    fn cli_outside_path_and_ide_symlink() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let cli = home.join(".local/bin/agy");
        executable(&cli);
        let root = home.join("Custom IDE");
        let exe = root.join("bin/antigravity-ide");
        let main = root.join("resources/app/out/main.js");
        executable(&exe);
        file(&main, b"resetIsTierGCPTos(),this.foo.isGoogleInternal");
        fs::create_dir(home.join("bin")).unwrap();
        symlink(&exe, home.join("bin/antigravity-ide")).unwrap();
        let show = panel(home).arg("show").output().unwrap();
        let text = String::from_utf8(show.stdout).unwrap();
        for p in [&cli, &exe, &main] {
            assert!(text.contains(p.to_str().unwrap()), "{text}");
        }
    }

    #[test]
    fn pinned_target_and_launcher_precedence() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let root = home.join("Custom App");
        let exe = root.join("antigravity");
        let server = root.join("resources/bin/language_server");
        executable(&exe);
        file(&server, b"local");
        let config = serde_json::json!({"app":{"executable":exe}});
        file(
            &home.join("state/panel.json"),
            config.to_string().as_bytes(),
        );
        let other = home.join(".local/opt/Antigravity/resources/bin/language_server");
        file(&other, b"other");
        executable(&home.join(".local/bin/antigravity"));
        for (explicit, expected) in [(false, &server), (true, &other)] {
            let mut cmd = panel(home);
            if explicit {
                cmd.env("PAGY_APP", &other);
            }
            let show = cmd.arg("show").output().unwrap();
            let text = String::from_utf8(show.stdout).unwrap();
            assert!(text.contains(expected.to_str().unwrap()), "{text}");
            assert!(text.contains(exe.to_str().unwrap()));
        }
    }
}
