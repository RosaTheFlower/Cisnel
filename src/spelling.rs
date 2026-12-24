// SPDX-License-Identifier: GPL-3.0-or-later
//! Verificação ortográfica local, sem rede. Dicionários em dicionarios/.
use anyhow::{Context, Result};
use std::{io::Read, sync::OnceLock};

const DATA: &[u8] = include_bytes!("../dicionarios/dicionarios.zip");
pub const LANGUAGES: [&str; 2] = ["Português", "Inglês"];
static LOADED: [OnceLock<Result<spellbook::Dictionary, String>>; 2] =
    [OnceLock::new(), OnceLock::new()];

fn load(language: usize) -> Result<spellbook::Dictionary> {
    let key = ["pt", "en"].get(language).context("Idioma desconhecido")?;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(DATA))?;
    let mut read = |ext: &str| -> Result<String> {
        let mut text = String::new();
        zip.by_name(&format!("{key}.{ext}"))?
            .read_to_string(&mut text)?;
        Ok(text)
    };
    let (aff, dic) = (read("aff")?, read("dic")?);
    spellbook::Dictionary::new(&aff, &dic).map_err(|e| anyhow::anyhow!("Dicionário inválido: {e}"))
}
fn dictionary(language: usize) -> Result<&'static spellbook::Dictionary> {
    LOADED
        .get(language)
        .context("Idioma desconhecido")?
        .get_or_init(|| load(language).map_err(|e| format!("{e:#}")))
        .as_ref()
        .map_err(|e| anyhow::anyhow!("{e}"))
}
/// Trechos em bytes das palavras não reconhecidas.
pub fn check(
    text: &str,
    language: usize,
    ignored: &[String],
) -> Result<Vec<std::ops::Range<usize>>> {
    let dict = dictionary(language)?;
    let mut out = Vec::new();
    let mut start = None;
    let mut ends: Vec<(usize, char)> = text.char_indices().collect();
    ends.push((text.len(), ' '));
    for (i, c) in ends {
        let joins = matches!(c, '-' | '\'' | '’') && start.is_some();
        if c.is_alphanumeric() || joins {
            start.get_or_insert(i);
        } else if let Some(from) = start.take() {
            let word = text[from..i].trim_end_matches(['-', '\'', '’']);
            let plain = word.chars().any(|c| c.is_numeric()) || word.chars().count() < 2;
            if !plain && !ignored.iter().any(|w| w == word) && !dict.check(word) {
                out.push(from..from + word.len());
            }
        }
    }
    Ok(out)
}
pub fn suggest(word: &str, language: usize) -> Result<Vec<String>> {
    let mut out = Vec::new();
    dictionary(language)?.suggest(word, &mut out);
    out.truncate(8);
    Ok(out)
}

#[test]
fn finds_errors_and_suggests_in_both_languages() -> Result<()> {
    let text = "A maçã está na meza. Guarda-chuva, água e coraçao 2x!";
    let words: Vec<_> = check(text, 0, &[])?.into_iter().map(|r| &text[r]).collect();
    assert_eq!(words, ["meza", "coraçao"]);
    assert!(suggest("meza", 0)?.contains(&"mesa".to_owned()));
    assert!(suggest("coraçao", 0)?.contains(&"coração".to_owned()));
    assert!(check(text, 0, &["meza".into(), "coraçao".into()])?.is_empty());
    let text = "Happy birthdey";
    assert_eq!(&text[check(text, 1, &[])?[0].clone()], "birthdey");
    Ok(())
}
