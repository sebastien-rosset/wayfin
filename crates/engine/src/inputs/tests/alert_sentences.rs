//! SPEC-0180, criteria 7 and 10: the alert sentences in the pipeline.

use super::*;

#[test]
fn alert_sentences_raise_keep_and_end_alerts() {
    use engine_api::Condition::{Active, Ended, Unknown};
    let mut p = pipeline(&["bridge"]);
    let devices = |p: &Pipeline| {
        p.alerts()
            .load()
            .iter()
            .filter(|a| a.identity.kind == "device.alert")
            .map(|a| (a.condition, a.details.text.clone()))
            .collect::<Vec<_>>()
    };
    let say = |p: &mut Pipeline, millis: u64, body: &str| {
        line(p, 0, millis, sentence(body));
        p.tick(ms(millis));
    };
    say(&mut p, 100, "RAALF,2,1,4,,B,A,V,SAL,3012,2,1,0,Lost ");
    say(&mut p, 200, "RAALF,2,2,4,,,,,,3012,,,,target 7");
    say(&mut p, 300, "FRALA,143955,FR,OT,00,901,H,V,Syst Fault");
    let lost = Some("Lost target 7".to_owned());
    let fault = Some("Syst Fault".to_owned());
    assert_eq!(
        devices(&p),
        [(Active, lost.clone()), (Active, fault.clone())]
    );
    say(&mut p, 50_000, "RAALC,1,1,0,1,SAL,3012,2,1");
    p.tick(ms(70_000));
    assert_eq!(
        devices(&p),
        [(Active, lost.clone()), (Unknown, fault.clone())]
    );
    say(&mut p, 71_000, "RAALF,1,1,5,,B,A,N,SAL,3012,2,2,0,");
    say(&mut p, 72_000, "FRALA,144000,FR,OT,00,901,N,V,Syst Fault");
    assert_eq!(devices(&p), [(Ended, lost), (Ended, fault)]);
}
