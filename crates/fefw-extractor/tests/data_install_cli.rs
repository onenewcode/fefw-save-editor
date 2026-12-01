use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

use fefw_assets::catalog::{
    CommonCatalogArchive, FlagDisplayInfo, ItemDisplayInfo, JobDisplayInfo, LanguageCatalogArchive,
    SkillDisplayInfo, UnitDisplayInfo,
};

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    root: PathBuf,
    source: PathBuf,
    archive: PathBuf,
    install: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let number = NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "fefw_data_install_cli_{}_{}",
            std::process::id(),
            number
        ));
        let source = root.join("source");
        let install = root.join("installed");
        fs::create_dir_all(source.join("common")).expect("create common directory");
        fs::create_dir_all(source.join("en")).expect("create language directory");
        let common = CommonCatalogArchive {
            format_version: fefw_assets::catalog::COMMON_CATALOG_FORMAT_VERSION,
            support_pairs: Vec::new(),
            support_point_characters: Vec::new(),
            support_char_pids: Vec::new(),
        };
        fs::write(
            source.join("common/common.rkyv"),
            rkyv::to_bytes::<rkyv::rancor::Error>(&common).expect("serialize common catalog"),
        )
        .expect("write common catalog");
        let mut language = LanguageCatalogArchive {
            lang: "en".to_owned(),
            units: vec![UnitDisplayInfo {
                hash: 1,
                pid: "PID_TEST".to_owned(),
                name: "Unit".to_owned(),
                kind: "char".to_owned(),
            }],
            jobs: Vec::<JobDisplayInfo>::new(),
            items: Vec::<ItemDisplayInfo>::new(),
            skills: Vec::<SkillDisplayInfo>::new(),
            flags: Vec::<FlagDisplayInfo>::new(),
            support_chars: Vec::new(),
        };
        language.sort_indices();
        fs::write(
            source.join("en/catalog.rkyv"),
            rkyv::to_bytes::<rkyv::rancor::Error>(&language).expect("serialize language catalog"),
        )
        .expect("write language catalog");
        let archive = source.join("fefw-assets-data.tar.zst");
        let output = Command::new(env!("CARGO_BIN_EXE_fefw-extractor"))
            .args(["data", "pack", "--data"])
            .arg(&source)
            .args(["--out"])
            .arg(&source)
            .output()
            .expect("run data pack");
        assert!(output.status.success(), "{}", log(&output));
        Self {
            root,
            source,
            archive,
            install,
        }
    }

    fn install(&self, extra: &[&str]) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_fefw-extractor"));
        command
            .args(["data", "install", "--archive"])
            .arg(&self.archive)
            .args(extra)
            .env("RUST_LOG", "fefw_extractor=info")
            .env("NO_COLOR", "1");
        command.output().expect("run data install")
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn log(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

#[test]
fn data_install_writes_the_explicit_destination_and_preserves_it_on_failure() {
    let fixture = Fixture::new();
    let installed = fixture.install(&["--data", fixture.install.to_str().unwrap()]);
    assert!(installed.status.success(), "{}", log(&installed));
    assert!(fixture.install.join("common/common.rkyv").is_file());
    assert!(fixture.install.join("en/catalog.rkyv").is_file());

    let marker = fixture.install.join("keep.txt");
    fs::write(&marker, b"keep").expect("write marker");
    let missing_archive = fixture.root.join("missing.tar.zst");
    let failed = Command::new(env!("CARGO_BIN_EXE_fefw-extractor"))
        .args(["data", "install", "--archive"])
        .arg(&missing_archive)
        .args(["--data"])
        .arg(&fixture.install)
        .output()
        .expect("run failing data install");
    assert!(!failed.status.success());
    assert_eq!(fs::read(&marker).expect("old install remains"), b"keep");
    assert_eq!(
        fs::read_dir(&fixture.install)
            .expect("installed directory readable")
            .filter_map(Result::ok)
            .count(),
        3
    );
    assert!(!fixture.source.join("missing.tar.zst").exists());
}

#[test]
fn data_install_defaults_to_fefw_data_dir() {
    let fixture = Fixture::new();
    let installed = Command::new(env!("CARGO_BIN_EXE_fefw-extractor"))
        .args(["data", "install", "--archive"])
        .arg(&fixture.archive)
        .env("FEFW_DATA_DIR", &fixture.install)
        .env("RUST_LOG", "fefw_extractor=info")
        .env("NO_COLOR", "1")
        .output()
        .expect("run default data install");
    assert!(installed.status.success(), "{}", log(&installed));
    assert!(fixture.install.join("common/common.rkyv").is_file());
}
