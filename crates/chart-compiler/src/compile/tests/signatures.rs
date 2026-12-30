//! SPEC-0213: signed exchange sets.

use std::path::PathBuf;

use engine_api::{CertificateError, ChartSigning};

use super::*;
use crate::certificate::{install_certificate, installed_certificate};
use crate::s100::archive::tests::zipped;
use crate::s100::signature::signing::{Holder, base64, certify, pem};
use crate::s101::tests::Built;

const NAME: &str = "101XX00TEST1";
const BASE: &str = "S-101/DATASET_FILES/101XX00TEST1.000";
const UPDATE: &str = "S-101/DATASET_FILES/101XX00TEST1.001";
const NOTE: &str = "S-101/SUPPORT_FILES/NOTE.TXT";

/// A scheme administrator, a coordinator under it and a data server under one of them.
struct Scheme {
    root: Holder,
    coordinator: Holder,
    server: Holder,
}

fn scheme(coordinated: bool, authority: bool, year: u8) -> Scheme {
    let root = certify("root", None, true, 40);
    let coordinator = certify("coordinator", Some(&root), authority, 40);
    let issuer = if coordinated { &coordinator } else { &root };
    let server = certify("server", Some(issuer), false, year);
    Scheme {
        root,
        coordinator,
        server,
    }
}

fn cell(edition: &'static str) -> Vec<u8> {
    let mut built = Built::new();
    built.edition = edition;
    // The update changes no record.
    if edition == "3.0" {
        let note = [("fileReference", 1, 0, "file::NOTE.TXT")];
        built.feature(1, "LandArea", &note, &[]);
    }
    built.bytes()
}

/// How a set differs from a sound one.
#[derive(Default, Clone, Copy)]
struct Fault {
    /// This file is changed after it was signed.
    changed: Option<&'static str>,
    /// This file is listed without a signature.
    unsigned: Option<&'static str>,
    /// This file is signed as by another algorithm.
    otherwise: Option<&'static str>,
    catalogue_changed: bool,
    no_catalogue_signature: bool,
    compressed: bool,
    /// These are signed by a certificate that ran out in 2021.
    old: Option<&'static str>,
    /// This file is not in the set.
    without: Option<&'static str>,
}

fn set(dir: &Dir, scheme: &Scheme, fault: Fault) -> PathBuf {
    let root = dir.0.join("set/S100_ROOT");
    let _ = std::fs::remove_dir_all(dir.0.join("set"));
    std::fs::create_dir_all(root.join("S-101/DATASET_FILES")).unwrap();
    std::fs::create_dir_all(root.join("S-101/SUPPORT_FILES")).unwrap();
    let files = [
        (BASE, cell("3.0")),
        (UPDATE, cell("3.1")),
        (NOTE, b"note".to_vec()),
    ];
    let old = certify("old", Some(&scheme.root), false, 21);
    let mut listed = String::new();
    for (name, bytes) in files {
        let signer = if fault.old == Some(name) {
            "old"
        } else {
            "server"
        };
        let key = if signer == "old" {
            &old.key
        } else {
            &scheme.server.key
        };
        if fault.without == Some(name) {
            continue;
        }
        let signature = base64(&key.sign(&bytes));
        let mut bytes = if fault.compressed {
            zipped("x", &bytes, 8)
        } else {
            bytes
        };
        if fault.changed == Some(name) {
            // Still readable, so that only the signature can tell.
            bytes = if name == NOTE {
                b"nose".to_vec()
            } else {
                cell(if name == BASE { "3.0" } else { "3.1" })
                    .into_iter()
                    .chain([0x1e])
                    .collect()
            };
        }
        std::fs::write(root.join(name), bytes).unwrap();
        let algorithm = if fault.otherwise == Some(name) {
            "DSA"
        } else {
            "ECDSA-384-SHA2"
        };
        let signature = if fault.unsigned == Some(name) {
            String::new()
        } else {
            format!(
                "<digitalSignatureReference>{algorithm}</digitalSignatureReference>\
                 <digitalSignatureValue><S100_SE_SignatureOnData certificateRef=\"{signer}\" \
                 dataStatus=\"unencrypted\" id=\"s\">{signature}</S100_SE_SignatureOnData>\
                 </digitalSignatureValue>"
            )
        };
        let element = if name == NOTE {
            "S100_SupportFileDiscoveryMetadata"
        } else {
            "S100_DatasetDiscoveryMetadata"
        };
        listed.push_str(&format!(
            "<{element}><fileName>{name}</fileName><issueDate>2026-04-01</issueDate>\
             <compressionFlag>{}</compressionFlag>\
             <productSpecification><productIdentifier>S-101</productIdentifier>\
             </productSpecification>{signature}</{element}>",
            fault.compressed
        ));
    }
    let certificates = format!(
        "<certificates><schemeAdministrator id=\"IHO\"/>\
         <certificate id=\"coordinator\" issuer=\"IHO\">{}</certificate>\
         <certificate id=\"server\" issuer=\"IHO\">{}</certificate>\
         <certificate id=\"old\" issuer=\"IHO\">{}</certificate></certificates>",
        base64(&scheme.coordinator.der),
        base64(&scheme.server.der),
        base64(&old.der)
    );
    let catalogue =
        format!("<S100_ExchangeCatalogue>{certificates}{listed}</S100_ExchangeCatalogue>");
    let signer = if fault.old == Some("CATALOG.XML") {
        "old"
    } else {
        "server"
    };
    let key = if signer == "old" {
        &old.key
    } else {
        &scheme.server.key
    };
    let signature = base64(&key.sign(catalogue.as_bytes()));
    let written = if fault.catalogue_changed {
        catalogue.replace("2026-04-01", "2026-04-02")
    } else {
        catalogue
    };
    std::fs::write(root.join("CATALOG.XML"), written).unwrap();
    if !fault.no_catalogue_signature {
        let standalone = format!(
            "<StandaloneDigitalSignature><filename>CATALOG.XML</filename>{certificates}\
             <digitalSignature certificateRef=\"{signer}\" id=\"c\">{signature}</digitalSignature>\
             </StandaloneDigitalSignature>"
        );
        std::fs::write(root.join("CATALOG.SIGN"), standalone).unwrap();
    }
    root
}

fn install(dir: &Dir, holder: &Holder) {
    std::fs::create_dir_all(dir.data()).unwrap();
    std::fs::write(dir.data().join("IHO.PEM"), pem(&holder.der)).unwrap();
}

fn compiled(dir: &Dir, scheme: &Scheme, fault: Fault) -> Result<Report, CompileError> {
    // A store of its own for each, with what was installed.
    let installed = std::fs::read(dir.data().join("IHO.PEM")).ok();
    let _ = std::fs::remove_dir_all(dir.data());
    std::fs::create_dir_all(dir.data()).unwrap();
    if let Some(installed) = installed {
        std::fs::write(dir.data().join("IHO.PEM"), installed).unwrap();
    }
    compile(&set(dir, scheme, fault), &dir.data())
}

/// The one cell's outcome and warnings, and the update it holds and its note.
fn result(dir: &Dir, report: &Report) -> (Outcome, Vec<Warning>, Option<u32>, Option<Vec<u8>>) {
    assert_eq!(report.cells.len(), 1, "{report:?}");
    let charts = Charts::open(&dir.data()).unwrap();
    let cell = &report.cells[0];
    let update = charts.header(NAME).unwrap().map(|h| h.update);
    let note = charts.file(NAME, "file::NOTE.TXT").unwrap();
    (cell.outcome, cell.warnings.clone(), update, note)
}

fn added(warnings: &[Warning]) -> (Outcome, Vec<Warning>, Option<u32>, Option<Vec<u8>>) {
    let note = Some(b"note".to_vec());
    (Outcome::Added, warnings.to_vec(), Some(1), note)
}

const REFUSED: Outcome = Outcome::Refused {
    why: Why::Signature,
    marked: false,
};

#[test]
fn what_is_signed_under_the_installed_certificate_is_added() {
    // Criterion 1.
    for (coordinated, compressed) in [(false, false), (true, false), (false, true)] {
        let dir = Dir::new();
        let scheme = scheme(coordinated, true, 40);
        install(&dir, &scheme.root);
        let fault = Fault {
            compressed,
            ..Fault::default()
        };
        let report = compiled(&dir, &scheme, fault).unwrap();
        assert_eq!(result(&dir, &report), added(&[]), "{coordinated}");
    }
}

#[test]
fn what_is_not_as_signed_is_refused() {
    // Criterion 2.
    let dir = Dir::new();
    let sound = scheme(false, true, 40);
    install(&dir, &sound.root);
    let faults = |name| {
        [
            Fault {
                changed: Some(name),
                ..Fault::default()
            },
            Fault {
                unsigned: Some(name),
                ..Fault::default()
            },
            Fault {
                otherwise: Some(name),
                ..Fault::default()
            },
        ]
    };
    for fault in faults(BASE) {
        let report = compiled(&dir, &sound, fault).unwrap();
        assert_eq!(result(&dir, &report).0, REFUSED);
    }
    for fault in faults(UPDATE) {
        let report = compiled(&dir, &sound, fault).unwrap();
        let (outcome, _, update, _) = result(&dir, &report);
        assert_eq!((outcome, update), (Outcome::Added, Some(0)));
    }
    for fault in faults(NOTE) {
        let report = compiled(&dir, &sound, fault).unwrap();
        assert_eq!(result(&dir, &report).3, None);
    }
    // Under another administrator, and under a coordinator that may certify no one.
    install(&dir, &certify("root", None, true, 40));
    assert!(matches!(
        compiled(&dir, &sound, Fault::default()),
        Err(CompileError::Signature)
    ));
    let other = scheme(true, false, 40);
    install(&dir, &other.root);
    assert!(matches!(
        compiled(&dir, &other, Fault::default()),
        Err(CompileError::Signature)
    ));
}

#[test]
fn a_catalogue_that_is_not_as_signed_refuses_the_set() {
    // Criterion 3.
    let dir = Dir::new();
    let scheme = scheme(false, true, 40);
    install(&dir, &scheme.root);
    for fault in [
        Fault {
            catalogue_changed: true,
            ..Fault::default()
        },
        Fault {
            no_catalogue_signature: true,
            ..Fault::default()
        },
    ] {
        assert!(matches!(
            compiled(&dir, &scheme, fault),
            Err(CompileError::Signature)
        ));
    }
}

#[test]
fn without_a_certificate_the_cells_are_unverified_and_must_still_match() {
    // Criterion 4.
    let dir = Dir::new();
    let scheme = scheme(false, true, 40);
    for fault in [
        Fault::default(),
        Fault {
            unsigned: Some(BASE),
            ..Fault::default()
        },
        Fault {
            no_catalogue_signature: true,
            ..Fault::default()
        },
    ] {
        let report = compiled(&dir, &scheme, fault).unwrap();
        assert_eq!(result(&dir, &report), added(&[Warning::Unverified]));
    }
    let fault = Fault {
        changed: Some(BASE),
        ..Fault::default()
    };
    let report = compiled(&dir, &scheme, fault).unwrap();
    assert_eq!(result(&dir, &report).0, REFUSED);
    let fault = Fault {
        catalogue_changed: true,
        ..Fault::default()
    };
    assert!(matches!(
        compiled(&dir, &scheme, fault),
        Err(CompileError::Signature)
    ));
}

#[test]
fn an_expired_certificate_warns() {
    // Criterion 5: the certificate ran out in 2021.
    let dir = Dir::new();
    let scheme = scheme(false, true, 21);
    install(&dir, &scheme.root);
    let report = compiled(&dir, &scheme, Fault::default()).unwrap();
    assert_eq!(result(&dir, &report), added(&[Warning::CertificateExpired]));
    // The catalogue's signer or a support file's alone says it too.
    let current = self::scheme(false, true, 40);
    install(&dir, &current.root);
    for name in ["CATALOG.XML", NOTE, UPDATE] {
        let fault = Fault {
            old: Some(name),
            ..Fault::default()
        };
        let report = compiled(&dir, &current, fault).unwrap();
        let expected = added(&[Warning::CertificateExpired]);
        assert_eq!(result(&dir, &report), expected, "{name}");
    }
}

#[test]
fn an_s57_cell_cannot_take_the_name_of_an_s101_one() {
    // Criterion 8: an S-57 set is not signed, and must not stand in for a signed cell.
    let dir = Dir::new();
    let scheme = scheme(false, true, 40);
    install(&dir, &scheme.root);
    compile(&set(&dir, &scheme, Fault::default()), &dir.data()).unwrap();
    // Listed under the name, and named so only inside the file.
    let mut inside = crate::s57::tests::update::base();
    inside.dsid.name = "101XX00TEST1.000";
    for (file, bytes) in [
        (format!("XX5TEST1/{NAME}.000"), inside.bytes()),
        ("XX5TEST1/XX5OTHER.000".to_owned(), inside.bytes()),
    ] {
        let root = dir.set(&[(&file, Some(bytes))]);
        let report = compile(&root, &dir.data()).unwrap();
        assert_eq!(
            report.cells[0].outcome,
            Outcome::Refused {
                why: Why::Product,
                marked: false
            },
            "{file}"
        );
        let charts = Charts::open(&dir.data()).unwrap();
        let header = charts.header(NAME).unwrap().unwrap();
        assert_eq!(
            (header.edition, header.update, header.behind.is_none()),
            (3, 1, true)
        );
    }
}

#[test]
fn an_installed_file_that_is_no_certificate_refuses_the_set() {
    // Criterion 6.
    let dir = Dir::new();
    std::fs::create_dir_all(dir.data()).unwrap();
    std::fs::write(dir.data().join("IHO.PEM"), b"not one").unwrap();
    assert!(matches!(
        compiled(&dir, &scheme(false, true, 40), Fault::default()),
        Err(CompileError::Certificate)
    ));
}

#[test]
fn a_file_over_the_size_is_refused_as_too_large_not_as_unsigned() {
    // Criterion 2.
    let dir = Dir::new();
    let scheme = scheme(false, true, 40);
    install(&dir, &scheme.root);
    let root = set(&dir, &scheme, Fault::default());
    for (size, why) in [
        (MAX_BYTES, Why::Signature),
        (MAX_BYTES + 1, Why::Read(Refusal::TooLarge)),
    ] {
        std::fs::write(root.join(BASE), vec![0; size]).unwrap();
        let report = compile(&root, &dir.data()).unwrap();
        let refused = Outcome::Refused { why, marked: false };
        assert_eq!(report.cells[0].outcome, refused);
    }
}

/// Who the stored cell says signed it.
fn signing(dir: &Dir) -> ChartSigning {
    let charts = Charts::open(&dir.data()).unwrap();
    charts.header(NAME).unwrap().unwrap().signing
}

#[test]
fn the_certificate_is_installed_and_read() {
    // Criterion 9.
    let dir = Dir::new();
    assert_eq!(installed_certificate(&dir.data()), Ok(None));
    for (year, expired) in [(40, false), (21, true)] {
        let root = certify("root", None, true, year);
        for bytes in [pem(&root.der).into_bytes(), root.der.clone()] {
            let file = dir.0.join("given");
            std::fs::write(&file, bytes).unwrap();
            let read = install_certificate(&file, &dir.data()).unwrap();
            assert!(read.subject.contains("root"), "{}", read.subject);
            assert_eq!(
                (read.expires.0, read.expired),
                (2000 + u16::from(year), expired)
            );
            assert_eq!(installed_certificate(&dir.data()), Ok(Some(read)));
        }
    }
}

#[test]
fn what_is_no_certificate_is_not_installed() {
    // Criterion 10.
    let dir = Dir::new();
    let file = dir.0.join("given");
    std::fs::write(&file, pem(&certify("root", None, true, 40).der)).unwrap();
    let first = install_certificate(&file, &dir.data()).unwrap();
    for bytes in [b"not one".to_vec(), vec![0x30; 1 << 20]] {
        std::fs::write(&file, bytes).unwrap();
        assert!(matches!(
            install_certificate(&file, &dir.data()),
            Err(CertificateError::NotACertificate(_))
        ));
    }
    assert!(matches!(
        install_certificate(&dir.0.join("none"), &dir.data()),
        Err(CertificateError::NotACertificate(_))
    ));
    assert_eq!(installed_certificate(&dir.data()), Ok(Some(first)));
    std::fs::write(dir.data().join("IHO.PEM"), b"not one").unwrap();
    assert!(matches!(
        installed_certificate(&dir.data()),
        Err(CertificateError::NotACertificate(_))
    ));
}

#[test]
fn a_stored_cell_says_whether_its_signatures_were_established() {
    // Criterion 11.
    let dir = Dir::new();
    let scheme = scheme(false, true, 40);
    compiled(&dir, &scheme, Fault::default()).unwrap();
    assert_eq!(signing(&dir), ChartSigning::Unverified);
    install(&dir, &scheme.root);
    compiled(&dir, &scheme, Fault::default()).unwrap();
    assert_eq!(signing(&dir), ChartSigning::Verified);

    let dir = Dir::new();
    let bytes = crate::s57::tests::update::base().bytes();
    let root = dir.set(&[("XX5TEST1/XX5TEST1.000", Some(bytes))]);
    let report = compile(&root, &dir.data()).unwrap();
    let charts = Charts::open(&dir.data()).unwrap();
    let header = charts.header(&report.cells[0].name).unwrap().unwrap();
    assert_eq!(header.signing, ChartSigning::NotSigned);
}

#[test]
fn a_signed_update_does_not_make_an_unverified_cell_verified() {
    // Criterion 12.
    let dir = Dir::new();
    let scheme = scheme(false, true, 40);
    let base = Fault {
        without: Some(UPDATE),
        ..Fault::default()
    };
    compiled(&dir, &scheme, base).unwrap();
    install(&dir, &scheme.root);
    let update = Fault {
        without: Some(BASE),
        ..Fault::default()
    };
    let report = compile(&set(&dir, &scheme, update), &dir.data()).unwrap();
    assert_eq!(report.cells[0].outcome, Outcome::Replaced);
    assert_eq!(report.cells[0].warnings, vec![Warning::Unverified]);
    assert_eq!(signing(&dir), ChartSigning::Unverified);
}

#[test]
fn a_verified_cell_keeps_no_file_that_was_not_verified() {
    // Criterion 11.
    let dir = Dir::new();
    let scheme = scheme(false, true, 40);
    compiled(&dir, &scheme, Fault::default()).unwrap();
    install(&dir, &scheme.root);
    let fault = Fault {
        unsigned: Some(NOTE),
        ..Fault::default()
    };
    let report = compile(&set(&dir, &scheme, fault), &dir.data()).unwrap();
    assert_eq!(report.cells[0].outcome, Outcome::Replaced);
    assert_eq!(signing(&dir), ChartSigning::Verified);
    let charts = Charts::open(&dir.data()).unwrap();
    assert_eq!(charts.file(NAME, "file::NOTE.TXT").unwrap(), None);
}

#[test]
fn a_certificate_that_cannot_check_s100_signatures_is_not_installed() {
    // Criterion 10: the S-63 administrator's certificate is a DSA one.
    let dir = Dir::new();
    let file = dir.0.join("given");
    std::fs::write(&file, include_str!("s63/s63-sa.pem")).unwrap();
    assert!(matches!(
        install_certificate(&file, &dir.data()),
        Err(CertificateError::NotACertificate(_))
    ));
    assert_eq!(installed_certificate(&dir.data()), Ok(None));
}

#[test]
fn an_unverified_update_makes_a_verified_cell_unverified() {
    // Criterion 11.
    let dir = Dir::new();
    let scheme = scheme(false, true, 40);
    install(&dir, &scheme.root);
    let base = Fault {
        without: Some(UPDATE),
        ..Fault::default()
    };
    compiled(&dir, &scheme, base).unwrap();
    assert_eq!(signing(&dir), ChartSigning::Verified);
    std::fs::remove_file(dir.data().join("IHO.PEM")).unwrap();
    let update = Fault {
        without: Some(BASE),
        ..Fault::default()
    };
    let report = compile(&set(&dir, &scheme, update), &dir.data()).unwrap();
    assert_eq!(report.cells[0].outcome, Outcome::Replaced);
    assert_eq!(signing(&dir), ChartSigning::Unverified);
}

#[test]
fn an_installed_certificate_that_cannot_be_read_is_not_taken_for_none() {
    // Criterion 9.
    let dir = Dir::new();
    std::fs::create_dir_all(dir.data().join("IHO.PEM")).unwrap();
    assert!(matches!(
        installed_certificate(&dir.data()),
        Err(CertificateError::Store(_))
    ));
}
