// SPDX-License-Identifier: GPL-3.0-or-later
//! Velocidade do corte, em passos de 0,1. Cada número inteiro vale perto de 1 cm por segundo.
use serde::Serializer;

pub const MIN: f64 = 0.1;
/// Maior velocidade entre todos os modelos.
pub const MOST: f64 = 30.;

pub fn valid(v: f64) -> bool {
    (MIN..=MOST).contains(&v)
}
/// Abaixo de 1 ou com vírgula. O protocolo conhecido só descreve números inteiros.
pub fn fine(v: f64) -> bool {
    v.fract() != 0.
}
/// Número escrito com ponto ou vírgula, arredondado para uma casa.
pub fn read(text: &str) -> Option<f64> {
    let v: f64 = text.trim().replace(',', ".").parse().ok()?;
    let v = (v * 10.).round() / 10.;
    valid(v).then_some(v)
}
pub fn show(v: f64) -> String {
    ((v * 10.).round() / 10.).to_string().replace('.', ",")
}
/// Um valor inteiro é gravado sem casas, para as versões anteriores abrirem o arquivo.
pub fn save<S: Serializer>(v: &f64, s: S) -> Result<S::Ok, S::Error> {
    if v.fract() == 0. && (0. ..=255.).contains(v) {
        s.serialize_u8(*v as u8)
    } else {
        s.serialize_f64(*v)
    }
}

#[test]
fn speeds_read_and_save() {
    #[derive(serde::Serialize, serde::Deserialize)]
    struct Kept {
        #[serde(serialize_with = "save")]
        speed: f64,
    }
    for (text, value) in [
        ("0,1", 0.1),
        ("2.5", 2.5),
        (" 30 ", 30.),
        ("4", 4.),
        ("0,14", 0.1),
    ] {
        assert_eq!(read(text), Some(value), "{text}");
    }
    for text in ["0", "0,04", "30,1", "-1", "x", "", "NaN", "inf"] {
        assert_eq!(read(text), None, "{text}");
    }
    let json = |speed| serde_json::to_string(&Kept { speed }).unwrap();
    assert_eq!(json(5.), r#"{"speed":5}"#);
    assert_eq!(json(0.3), r#"{"speed":0.3}"#);
    let old: Kept = serde_json::from_str(r#"{"speed":7}"#).unwrap();
    assert_eq!(
        (old.speed, show(old.speed), show(0.1)),
        (7., "7".into(), "0,1".into())
    );
}
