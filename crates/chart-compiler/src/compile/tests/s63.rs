//! SPEC-0218, criteria 1 to 9, on sets built here: encrypted and signed with keys made for the
//! tests. IHO's test data is not committed (see `tests/s63.rs`).

use blowfish::Blowfish;
use blowfish::cipher::{Array, BlockCipherEncrypt, KeyInit};
use dsa::signature::hazmat::PrehashSigner;
use dsa::{BoxedUint, Components, SigningKey, VerifyingKey};
use engine_api::ChartSigning;
use engine_api::{PermitError, PermitState};

use super::*;
use crate::s63::{Keys, add_permits, permits, user_permit};
use crate::s100::archive::tests::zipped;

/// The parameters of the test keys: those that Java has long given for 512 bits.
const P: &str = "FCA682CE8E12CABA26EFCCF7110E526DB078B05EDECBCD1EB4A208F3AE1617AE01F35B91A47E6DF63413C5E12ED0899BCD132ACD50D99151BDC43EE737592E17";
const Q: &str = "962EDDCC369CBA8EBB260EE6B6A126D9346E38C5";
const G: &str = "678471B27A9CF44EE91A49C5147DB1A9AAF244F05A434D6486931D2D14271B9E35030B71FD73DA179069B32E2935630E1C2062354D0DA20A6C416E50BE794CA4";

// The private and public halves of the Scheme Administrator's, the data server's and a
// stranger's key.
const SA: (&str, &str) = (
    "86B3917979222ECA914945A8D92FF5A3381BADFC",
    "36E29F0CE116C2488E40703EF8789941EA24F629DD1ADE9DD1E7EEBD066B8F5BA1F4C14EFC1ACC3D30E9675A6D7F0D4E87CF904CC89B8256BF11D476F121AF5B",
);
const DS: (&str, &str) = (
    "1063DDFEF3F0E75BFB326C455D2C0E85AD6FA793",
    "50C874289CEDC82437BF3548C241F8CAA0660A9B4FC1ECA12059D612834DEA1C9D32097CDDB0978C1D6EB2546ECB1E4658DD4F7FD69BCA7657F8615D3149E9D4",
);
const OTHER: (&str, &str) = (
    "75F64E8FB0B2939F697C9E0F749C3F4B5D4FA91E",
    "770F91F4D27D8600D1EBFA04A597F754C679AC968D93CB2E9A1091675B6DCC8487A941743AB5C36A1F7CCD19514DB9D3BC7AC98E8195F2FE9E037D089E47C170",
);

const SA_CERTIFICATE: &str = include_str!("s63/s63-sa.pem");
const OLD_CERTIFICATE: &str = include_str!("s63/s63-sa-old.pem");

/// IHO's generic credentials for testing, which it publishes.
const M_ID: &str = "10";
const M_KEY: &str = "10121";
const HW_ID: &str = "12345";

const CELL_KEY: [u8; 5] = [0xC1, 0xCB, 0x51, 0x8E, 0x9C];
const NEXT_KEY: [u8; 5] = [0x42, 0x15, 0x71, 0xCC, 0x66];
const THIRD_KEY: [u8; 5] = [0x13, 0x57, 0x9B, 0xDF, 0x24];
const SIGNATURE_BASE: &str = "XX5TEST1/XXMTEST1";

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

/// Blowfish in blocks, padded as S-63 pads.
fn encrypted(key: &[u8], bytes: &[u8]) -> Vec<u8> {
    let cipher: Blowfish = Blowfish::new_from_slice(key).unwrap();
    let pad = 8 - bytes.len() % 8;
    let mut out = bytes.to_vec();
    out.resize(bytes.len() + pad, pad as u8);
    for block in out.as_chunks_mut::<8>().0 {
        let mut one = Array::from(*block);
        cipher.encrypt_block(&mut one);
        block.copy_from_slice(&one);
    }
    out
}

fn number(text: &str) -> BoxedUint {
    let bytes: Vec<u8> = (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
        .collect();
    BoxedUint::from_be_slice(&bytes, (bytes.len() * 8) as u32).unwrap()
}

/// R and S of the signature that the key gives of the bytes.
fn signed(key: (&str, &str), bytes: &[u8]) -> (String, String) {
    let components =
        Components::from_components_unchecked(number(P), number(Q), number(G)).unwrap();
    let public = VerifyingKey::from_components(components, number(key.1)).unwrap();
    let private = SigningKey::from_components(public, number(key.0)).unwrap();
    let hash = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA1_FOR_LEGACY_USE_ONLY, bytes);
    let signature = private.sign_prehash(hash.as_ref()).unwrap();
    // Twenty bytes, as S-63 writes them; the numbers are held in whole words.
    let digits = |bytes: &[u8]| hex(&bytes[bytes.len() - 20..]);
    (
        digits(&signature.r().to_be_bytes()),
        digits(&signature.s().to_be_bytes()),
    )
}

/// An element of a signature file: a header, and the digits in fours, ended by a full stop.
fn element(header: &str, digits: &str) -> String {
    let fours: Vec<&str> = digits
        .as_bytes()
        .chunks(4)
        .map(|four| std::str::from_utf8(four).unwrap())
        .collect();
    format!("// {header}\r\n{}.\r\n", fours.join(" "))
}

/// The signature file of an encrypted file, by the data server's key, which `administrator`
/// signs.
fn signature_file(file: &[u8], server: (&str, &str), administrator: (&str, &str)) -> Vec<u8> {
    let key = [
        element("BIG p", P),
        element("BIG q", Q),
        element("BIG g", G),
        element("BIG y", server.1),
    ]
    .concat();
    let own = signed(server, file);
    let theirs = signed(administrator, key.as_bytes());
    [
        element("Signature part R:", &own.0),
        element("Signature part S:", &own.1),
        element("Signature part R:", &theirs.0),
        element("Signature part S:", &theirs.1),
        key,
    ]
    .concat()
    .into_bytes()
}

/// A cell file as a data server sends it, under the key, and its signature file.
fn protected(name: &str, plain: &[u8], key: [u8; 5]) -> (Vec<u8>, Vec<u8>) {
    let file = encrypted(&key, &zipped(name, plain, 8));
    let signature = signature_file(&file, DS, SA);
    (file, signature)
}

/// A record of a permit file for the system of the hardware ID.
fn record(hardware: &str, cell: &str, expires: &str, keys: ([u8; 5], [u8; 5])) -> String {
    let six = format!("{hardware}{}", &hardware[..1]);
    let mut text = format!(
        "{cell}{expires}{}{}",
        hex(&encrypted(six.as_bytes(), &keys.0)),
        hex(&encrypted(six.as_bytes(), &keys.1))
    );
    let mut sum = flate2::Crc::new();
    sum.update(text.as_bytes());
    text.push_str(&hex(&encrypted(six.as_bytes(), &sum.sum().to_be_bytes())));
    text
}

fn permit_file(records: &[(String, &str)]) -> String {
    let mut text = ":DATE 20261201 10:00\r\n:VERSION 2\r\n:ENC\r\n".to_owned();
    for (record, server) in records {
        text.push_str(&format!("{record},0,3,{server},\r\n"));
    }
    text + ":ECS\r\n"
}

/// Where the crew puts the credentials (SPEC-0311, criterion 14).
fn write_credentials(data: &std::path::Path, text: &str) {
    std::fs::create_dir_all(data.join("secrets")).unwrap();
    std::fs::write(data.join("secrets/s63"), text).unwrap();
}

impl Dir {
    fn credentials(&self) {
        let text = format!("m_id = \"{M_ID}\"\nm_key = \"{M_KEY}\"\nhw_id = \"{HW_ID}\"\n");
        write_credentials(&self.data(), &text);
    }

    fn install(&self, text: &str) -> Vec<Option<String>> {
        let file = self.0.join("PERMIT.TXT");
        std::fs::write(&file, text).unwrap();
        let done = add_permits(&file, &self.data()).unwrap();
        done.into_iter().map(|one| one.refused).collect()
    }

    /// Credentials, and a permit for the test cell to the day.
    fn permitted(&self, expires: &str) {
        self.credentials();
        let record = record(HW_ID, "XX5TEST1", expires, (CELL_KEY, NEXT_KEY));
        assert_eq!(self.install(&permit_file(&[(record, "PM")])), [None]);
    }

    fn administrator(&self, certificate: &str) {
        std::fs::write(self.data().join("IHO.CRT"), certificate).unwrap();
    }

    /// A protected set of the files, each with its signature file.
    fn protected(&self, files: &[(&str, Vec<u8>, Vec<u8>)]) -> PathBuf {
        let listed: Vec<(&str, Option<Vec<u8>>)> = files
            .iter()
            .map(|(name, bytes, _)| (*name, Some(bytes.clone())))
            .collect();
        let root = self.set(&listed);
        for (name, _, signature) in files {
            let number = name.rsplit_once('.').unwrap().1;
            std::fs::write(root.join(format!("{SIGNATURE_BASE}.{number}")), signature).unwrap();
        }
        root
    }

    fn add(&self, files: &[(&str, Vec<u8>, Vec<u8>)]) -> Report {
        compile(&self.protected(files), &self.data()).unwrap()
    }
}

fn cell_file(
    name: &'static str,
    plain: Option<Vec<u8>>,
    key: [u8; 5],
) -> (&'static str, Vec<u8>, Vec<u8>) {
    let leaf = name.rsplit('/').next().unwrap();
    let (bytes, signature) = protected(leaf, &plain.unwrap(), key);
    (name, bytes, signature)
}

fn base_file() -> (&'static str, Vec<u8>, Vec<u8>) {
    cell_file(BASE, good(), CELL_KEY)
}

fn update_file() -> (&'static str, Vec<u8>, Vec<u8>) {
    cell_file(FIRST, first(), CELL_KEY)
}

fn refusal(report: &Report) -> Why {
    match report.cells[0].outcome {
        Outcome::Refused { why, .. } => why,
        other => panic!("{other:?}"),
    }
}

/// What the answer of adding a set says of the cell being behind.
fn said(report: &Report) -> Option<Staleness> {
    report.cells[0].behind.map(|behind| behind.why)
}

fn installed(dir: &Dir) -> Option<Staleness> {
    let cells = Charts::open(&dir.data()).unwrap().cells().unwrap();
    cells[0].behind.map(|behind| behind.why)
}

#[test]
fn the_user_permit_is_the_one_iho_gives_for_its_test_credentials() {
    // SPEC-0218, criterion 1.
    let dir = Dir::new();
    assert_eq!(user_permit(&dir.data()), Ok(None));
    dir.credentials();
    assert_eq!(
        user_permit(&dir.data()),
        Ok(Some("66B5CBFDF7E4139D5B6086C23130".to_owned()))
    );
    for text in [
        "m_id = 1",
        "m_id = \"10\"\nm_key = \"1012\"\nhw_id = \"12345\"\n",
    ] {
        write_credentials(&dir.data(), text);
        assert!(matches!(
            user_permit(&dir.data()),
            Err(PermitError::Credentials(_))
        ));
    }
}

#[test]
fn records_are_installed_or_refused_one_by_one() {
    // SPEC-0218, criterion 2.
    let dir = Dir::new();
    dir.credentials();
    let ours = record(HW_ID, "XX5TEST1", "99991231", (CELL_KEY, NEXT_KEY));
    let theirs = record("54321", "XX5TEST2", "99991231", (CELL_KEY, NEXT_KEY));
    let text = permit_file(&[(ours, "PM"), (theirs, "PM"), ("XX5".to_owned(), "PM")]);
    let done = dir.install(&text);
    assert_eq!(done[0], None);
    assert!(done[1].is_some() && done[2].is_some(), "{done:?}");
    // Another server's permit for the same cell is kept beside it.
    let other = record(HW_ID, "XX5TEST1", "20000101", (CELL_KEY, NEXT_KEY));
    assert_eq!(dir.install(&permit_file(&[(other, "GB")])), [None]);
    let listed = permits(&dir.data()).unwrap();
    let listed: Vec<_> = listed
        .iter()
        .map(|p| (p.cell.as_str(), p.server.as_str(), p.expires, p.state))
        .collect();
    assert_eq!(
        listed,
        [
            ("XX5TEST1", "GB", (2000, 1, 1), PermitState::Expired),
            ("XX5TEST1", "PM", (9999, 12, 31), PermitState::Valid),
        ]
    );
    let not = dir.0.join("notes.txt");
    std::fs::write(&not, "hello").unwrap();
    assert!(matches!(
        add_permits(&not, &dir.data()),
        Err(PermitError::NotAPermitFile(_))
    ));
}

fn signing(dir: &Dir) -> ChartSigning {
    let cells = Charts::open(&dir.data()).unwrap().cells().unwrap();
    cells[0].signing
}

#[test]
fn a_protected_set_is_compiled_like_a_plain_one() {
    // SPEC-0218, criterion 3.
    let dir = Dir::new();
    dir.permitted("99991231");
    let report = dir.add(&[base_file(), update_file()]);
    assert_eq!(outcomes(&report), one(Outcome::Added));
    assert_eq!(dir.stored(), Some((3, 1, None)));
    // A later update alone, under the next key, is applied to the stored cell.
    let second = cell_file(SECOND, Some(rename(2, 3, "two").bytes()), NEXT_KEY);
    let report = dir.add(&[second]);
    assert_eq!(outcomes(&report), one(Outcome::Replaced));
    assert_eq!(dir.stored(), Some((3, 2, None)));
}

#[test]
fn a_cell_that_cannot_be_opened_is_refused() {
    // SPEC-0218, criterion 4.
    let dir = Dir::new();
    assert_eq!(refusal(&dir.add(&[base_file()])), Why::NoCredentials);
    dir.credentials();
    assert_eq!(refusal(&dir.add(&[base_file()])), Why::NoPermit);
    dir.permitted("99991231");
    let other = cell_file(BASE, good(), [1, 2, 3, 4, 5]);
    assert_eq!(refusal(&dir.add(&[other])), Why::Decrypt);
    // An update that does not open counts as missing.
    let lost = cell_file(FIRST, first(), [1, 2, 3, 4, 5]);
    let report = dir.add(&[base_file(), lost]);
    assert_eq!(outcomes(&report), one(Outcome::Added));
    assert_eq!(dir.stored(), Some((3, 0, Some(Staleness::Missing))));
}

#[test]
fn a_file_that_is_not_signed_as_it_has_to_be_is_refused() {
    // SPEC-0218, criterion 5.
    let dir = Dir::new();
    dir.permitted("99991231");
    dir.administrator(SA_CERTIFICATE);
    let report = dir.add(&[base_file()]);
    assert_eq!(outcomes(&report), one(Outcome::Added));
    assert!(report.cells[0].warnings.is_empty(), "{report:?}");
    // SPEC-0213, criterion 11.
    assert_eq!(signing(&dir), ChartSigning::Verified);
    let (name, bytes, signature) = base_file();
    let mut changed = bytes.clone();
    changed[0] ^= 1;
    let stranger = signature_file(&bytes, OTHER, SA);
    let self_made = signature_file(&bytes, OTHER, OTHER);
    for (file, with) in [
        (changed, signature.clone()),
        (bytes.clone(), self_made),
        (bytes.clone(), b"// Signature part R:\r\n".to_vec()),
    ] {
        assert_eq!(refusal(&dir.add(&[(name, file, with)])), Why::Signature);
    }
    // A data server that the Administrator did sign may have any key.
    assert!(matches!(
        dir.add(&[(name, bytes, stranger)]).cells[0].outcome,
        Outcome::Replaced
    ));
    std::fs::write(dir.data().join("IHO.CRT"), "not a certificate").unwrap();
    assert_eq!(refusal(&dir.add(&[base_file()])), Why::Signature);
    dir.administrator(OLD_CERTIFICATE);
    let report = dir.add(&[base_file()]);
    assert_eq!(report.cells[0].warnings, [Warning::CertificateExpired]);
}

#[test]
fn without_the_certificate_a_cell_is_unverified_but_still_checked() {
    // SPEC-0218, criterion 6.
    let dir = Dir::new();
    dir.permitted("99991231");
    let report = dir.add(&[base_file()]);
    assert_eq!(report.cells[0].warnings, [Warning::Unverified]);
    assert_eq!(signing(&dir), ChartSigning::Unverified);
    let (name, mut bytes, signature) = base_file();
    bytes[0] ^= 1;
    assert_eq!(
        refusal(&dir.add(&[(name, bytes, signature)])),
        Why::Signature
    );
}

#[test]
fn an_expired_permit_takes_what_was_issued_in_time_and_says_so() {
    // SPEC-0218, criterion 7. The base is issued on 2026-12-02, update 2 the day after.
    let dir = Dir::new();
    dir.permitted("20261201");
    assert_eq!(refusal(&dir.add(&[base_file()])), Why::Expired);
    dir.permitted("20261202");
    let second = cell_file(SECOND, Some(rename(2, 3, "two").bytes()), CELL_KEY);
    let report = dir.add(&[base_file(), update_file(), second]);
    assert_eq!(outcomes(&report), one(Outcome::Added));
    assert_eq!(dir.stored(), Some((3, 1, Some(Staleness::Missing))));
    // The store goes on knowing of update 2. A boat that never met it has only the permit to say.
    let dir = Dir::new();
    dir.permitted("20261202");
    let report = dir.add(&[base_file(), update_file()]);
    assert_eq!(outcomes(&report), one(Outcome::Added));
    assert_eq!(said(&report), Some(Staleness::PermitExpired));
    assert_eq!(installed(&dir), Some(Staleness::PermitExpired));
    dir.permitted("99991231");
    assert_eq!(installed(&dir), None);
}

/// Whether the file holds the bytes, as they are or gzipped.
fn holds(file: &Path, wanted: &[u8]) -> bool {
    let bytes = std::fs::read(file).unwrap();
    bytes.windows(wanted.len()).any(|window| window == wanted)
}

#[test]
fn nothing_decrypted_is_kept() {
    // SPEC-0218, criterion 8.
    let dir = Dir::new();
    dir.permitted("99991231");
    dir.add(&[base_file()]);
    let charts = Charts::open(&dir.data()).unwrap();
    let kept = charts.sources("XX5TEST1").unwrap();
    assert_eq!(kept.get(&0), Some(&base_file().1));
    for entry in std::fs::read_dir(dir.data()).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            assert!(!holds(&path, &good().unwrap()[..64]), "{path:?}");
        }
    }
}

#[test]
fn any_bytes_are_refused_without_a_panic() {
    // SPEC-0218, criterion 9.
    let dir = Dir::new();
    dir.permitted("99991231");
    dir.administrator(SA_CERTIFICATE);
    let (name, bytes, signature) = base_file();
    for cut in [0, 1, 7, 8, 63] {
        let short = bytes[..cut].to_vec();
        let report = dir.add(&[(name, short.clone(), signature_file(&short, DS, SA))]);
        assert!(matches!(report.cells[0].outcome, Outcome::Refused { .. }));
        let report = dir.add(&[(name, bytes.clone(), signature[..cut].to_vec())]);
        assert!(matches!(report.cells[0].outcome, Outcome::Refused { .. }));
    }
    let text = "\u{e9}".repeat(100);
    let file = dir.0.join("PERMIT.TXT");
    std::fs::write(&file, format!(":ENC\r\n{text}\r\n")).unwrap();
    assert!(
        add_permits(&file, &dir.data()).unwrap()[0]
            .refused
            .is_some()
    );
}

#[test]
fn a_key_that_does_not_fit_its_order_is_refused_without_a_panic() {
    // SPEC-0218, criterion 9. A modulus smaller than the order, which `dsa` cannot take.
    let dir = Dir::new();
    dir.permitted("99991231");
    let (name, bytes, _) = base_file();
    let one = element("Signature part R:", &format!("{:040}", 1));
    let order = format!("{}FE", "FF".repeat(19));
    let signature = [
        one.clone(),
        one.clone(),
        one.clone(),
        one,
        element("BIG p", "03"),
        element("BIG q", &order),
        element("BIG g", "02"),
        element("BIG y", "02"),
    ]
    .concat()
    .into_bytes();
    assert_eq!(
        refusal(&dir.add(&[(name, bytes, signature)])),
        Why::Signature
    );
}

#[test]
fn protected_updates_are_not_applied_to_a_cell_kept_as_plain_files() {
    // SPEC-0218, criterion 8: kept beside plain files they would have to be decrypted, or the
    // cell could not be read again.
    let dir = Dir::new();
    dir.permitted("99991231");
    compile(&dir.set(&[(BASE, good())]), &dir.data()).unwrap();
    let report = dir.add(&[update_file()]);
    assert_eq!(
        outcomes(&report),
        one(Outcome::UpdatesOnly { marked: true })
    );
    assert_eq!(dir.stored(), Some((3, 0, Some(Staleness::Missing))));
    // The stored cell goes on taking plain updates.
    compile(&dir.set(&[(FIRST, first())]), &dir.data()).unwrap();
    assert_eq!(dir.stored(), Some((3, 1, None)));
}

#[test]
fn files_kept_under_an_earlier_cell_key_still_open() {
    // SPEC-0218, criterion 3. Next year's permit no longer has the base's key.
    let dir = Dir::new();
    dir.permitted("99991230");
    dir.add(&[base_file()]);
    let next = record(HW_ID, "XX5TEST1", "99991231", (NEXT_KEY, THIRD_KEY));
    assert_eq!(dir.install(&permit_file(&[(next, "PM")])), [None]);
    let update = cell_file(FIRST, first(), NEXT_KEY);
    let report = dir.add(&[update]);
    assert_eq!(outcomes(&report), one(Outcome::Replaced));
    assert_eq!(dir.stored(), Some((3, 1, None)));
}

#[test]
fn what_opening_a_cell_holds_is_no_more_than_its_files_may_be() {
    // SPEC-0218, criterion 9. Each update is small on disk and more than half of what may be held.
    let dir = Dir::new();
    dir.permitted("99991231");
    let large = vec![0; MAX_BYTES / 2 + 1];
    let root = dir.protected(&[
        base_file(),
        cell_file(FIRST, Some(large.clone()), CELL_KEY),
        cell_file(SECOND, Some(large), CELL_KEY),
    ]);
    let mut set = Set::open(root.clone(), Product::S57, &dir.data()).unwrap();
    let files = set.cells.get_mut("XX5TEST1").unwrap();
    let keys = Keys::read(&dir.data());
    assert_eq!(protected::open(&root, "XX5TEST1", files, &keys), None);
    let held: Vec<bool> = files
        .updates
        .values()
        .map(|listed| listed.opened.as_ref().unwrap().plain.is_some())
        .collect();
    assert_eq!(held, [true, false]);
}

#[test]
fn replacing_a_protected_cell_with_a_plain_one_is_said() {
    // SPEC-0218, criterion 5: nobody has signed what took its place.
    let dir = Dir::new();
    dir.permitted("99991231");
    dir.add(&[base_file()]);
    let report = compile(&dir.set(&[(BASE, good())]), &dir.data()).unwrap();
    assert_eq!(outcomes(&report), one(Outcome::Replaced));
    assert_eq!(report.cells[0].warnings, [Warning::ReplacedProtected]);
}

#[test]
fn a_base_issued_after_the_permit_leaves_the_stored_cell_and_its_updates() {
    // SPEC-0218, criterion 7. A base of 2026-12-02 under a permit to 2026-12-01.
    let dir = Dir::new();
    dir.permitted("99991231");
    dir.add(&[base_file()]);
    dir.permitted("20261201");
    let report = dir.add(&[base_file()]);
    assert_eq!(
        report.cells[0].outcome,
        Outcome::Refused {
            why: Why::Expired,
            marked: false
        }
    );
    assert_eq!(installed(&dir), Some(Staleness::PermitExpired));
}

#[test]
fn no_answer_holds_a_key() {
    // SPEC-0218, criterion 8.
    let dir = Dir::new();
    dir.permitted("99991231");
    let report = dir.add(&[base_file(), update_file()]);
    let kept = Charts::open(&dir.data())
        .unwrap()
        .sources("XX5TEST1")
        .unwrap();
    assert_eq!(kept.get(&1), Some(&update_file().1));
    let answers = format!("{report:?} {:?}", permits(&dir.data()).unwrap());
    let answers = answers.to_uppercase();
    for secret in [
        M_KEY.to_owned(),
        HW_ID.to_owned(),
        hex(&CELL_KEY),
        hex(&NEXT_KEY),
    ] {
        assert!(!answers.contains(&secret), "{answers}");
    }
}

#[test]
fn once_the_permit_has_ended_a_file_that_does_not_say_its_day_is_not_taken() {
    // SPEC-0218, criterion 7.
    let undated = || cell_file(BASE, Some(b"not a cell".to_vec()), CELL_KEY);
    let dir = Dir::new();
    dir.permitted("20261202");
    assert_eq!(refusal(&dir.add(&[undated()])), Why::Expired);
    dir.permitted("99991231");
    assert!(matches!(refusal(&dir.add(&[undated()])), Why::Read(_)));
}

/// Adds a set of the base and its first update with a product listing of these cells.
fn added_with_listing(dir: &Dir, cells: &str) -> Report {
    let root = dir.protected(&[base_file(), update_file()]);
    std::fs::create_dir_all(root.join("INFO")).unwrap();
    let listing =
        format!(":DATE 20261201 09:00\r\n:VERSION 2\r\n:CONTENT FULL\r\n:ENC\r\n{cells}:ECS\r\n");
    std::fs::write(root.join("INFO/PRODUCTS.TXT"), listing).unwrap();
    compile(&root, &dir.data()).unwrap()
}

/// A record of the listing: the cell, its edition and its latest update.
fn listed(edition: u32, update: &str) -> String {
    format!(
        "XX5TEST1.000,20261101,{edition},20261120,{update},25,49.0,-3.0,50.0,-2.0,\
         ,,,,,,,,,,,,,,,,,,,,,1,1,0,0,B1,\r\n"
    )
}

// SPEC-0218, criterion 11: a stored protected cell older than the product listing says.
#[test]
fn a_cell_older_than_the_product_listing_is_marked_behind() {
    // The set leaves the cell at edition 3, update 1.
    for (edition, update, expected) in [
        (3, "1", None),
        (3, "", None),
        (2, "9", None),
        (3, "2", Some(Staleness::Listed)),
        (4, "", Some(Staleness::Listed)),
        // Cancelled.
        (0, "", Some(Staleness::Listed)),
    ] {
        let dir = Dir::new();
        dir.permitted("99991231");
        added_with_listing(&dir, &listed(edition, update));
        assert_eq!(
            installed(&dir),
            expected,
            "edition {edition} update {update}"
        );
    }
}

// SPEC-0218, criterion 11: the listing says nothing of cells that are not protected.
#[test]
fn a_plain_cell_is_not_marked_by_a_product_listing() {
    let dir = Dir::new();
    let root = dir.set(&[(BASE, good())]);
    std::fs::create_dir_all(root.join("INFO")).unwrap();
    let listing = format!(":ENC\r\n{}", listed(9, ""));
    std::fs::write(root.join("INFO/PRODUCTS.TXT"), listing).unwrap();
    compile(&root, &dir.data()).unwrap();
    assert_eq!(installed(&dir), None);
}
