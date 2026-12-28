// SPDX-License-Identifier: GPL-3.0-or-later
//! Erros em palavras de quem usa: o que aconteceu e o que fazer. O texto técnico só fica quando
//! não há explicação para ele, porque aí é o que ajuda a achar o problema.

/// Trechos de erros conhecidos, do mais específico ao mais geral, e a explicação de cada um.
const KNOWN: &[(&[&str], &str)] = &[
    (
        &["write ", " bytes failed"],
        "A conexão com a máquina caiu durante o envio. Confira o cabo ou o Bluetooth e veja na folha até onde ela cortou antes de enviar de novo.",
    ),
    (
        &["status response not terminated"],
        "A máquina respondeu de um jeito que o programa não entendeu. Desligue e ligue a máquina e tente de novo.",
    ),
    (
        &["read failed"],
        "A máquina parou de responder. Confira se ela está ligada e tente de novo.",
    ),
    (
        &["Could not open Bluetooth"],
        "Não foi possível conectar por Bluetooth. Deixe a máquina ligada por perto, feche outros programas de corte e procure de novo em Conexão.",
    ),
    (
        &["TimeoutError"],
        "A máquina demorou demais para responder. Confira se ela está ligada, conectada e com o material carregado.",
    ),
    (
        &["BLEDisconnectedError"],
        "O Bluetooth caiu. Aproxime a máquina do computador e conecte de novo.",
    ),
    (
        &["Access denied"],
        "Outro programa está usando a máquina. Feche outros programas de corte e tente de novo.",
    ),
    (
        &["PermissionError"],
        "Outro programa está usando a máquina. Feche outros programas de corte e tente de novo.",
    ),
    (
        &["No such device"],
        "A máquina foi desconectada. Confira o cabo e procure de novo em Conexão.",
    ),
    (
        &["Python 3.13 indisponível"],
        "Esta cópia do Cisnel está sem a parte que fala com a máquina. Baixe o Cisnel.exe completo.",
    ),
    (
        &["Driver sem confirmação"],
        "O programa não recebeu a confirmação da máquina. Veja a folha antes de enviar de novo.",
    ),
    (
        &["Papel menor que o projeto"],
        "O papel escolhido na impressora é menor que a folha do projeto. Troque o papel ou a orientação na janela de impressão, ou diminua a folha.",
    ),
    (
        &["Falha de impressão"],
        "A impressão não saiu. Confira se a impressora está ligada, sem avisos e com papel, e tente de novo.",
    ),
    (
        &["Falha interna"],
        "Algo deu errado no programa. O seu projeto continua aberto. Salve uma cópia e tente de novo.",
    ),
    (
        &["memory allocation"],
        "Faltou memória. Feche outros programas ou diminua a imagem.",
    ),
];

/// Tira nomes internos como `ValueError:`, que vêm antes da mensagem.
fn bare(text: &str) -> String {
    let mut out = Vec::new();
    for part in text.split(": ") {
        let inner = !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_')
            && (part.ends_with("Error") || part.ends_with("Exception"));
        if !inner {
            out.push(part);
        }
    }
    if out.is_empty() {
        return text.to_owned();
    }
    out.join(": ")
}
/// Explica falhas de arquivo pelo motivo, e não pelo número que o sistema dá.
fn file_trouble(e: &std::io::Error) -> Option<&'static str> {
    use std::io::ErrorKind as K;
    // No Windows, 32 e 33 são arquivos presos por outro programa.
    if cfg!(windows) && matches!(e.raw_os_error(), Some(32 | 33)) {
        return Some("O arquivo está aberto em outro programa. Feche-o e tente de novo.");
    }
    Some(match e.kind() {
        K::NotFound => {
            "O arquivo ou a pasta não existe mais. Confira se foi movido, renomeado ou apagado."
        }
        K::PermissionDenied => {
            "Sem permissão para usar este arquivo ou pasta. Escolha outra pasta, como Documentos."
        }
        K::StorageFull => "O disco está cheio. Libere espaço e tente de novo.",
        K::UnexpectedEof => "O arquivo está incompleto. Ele pode ter sido copiado pela metade.",
        _ => return None,
    })
}
/// A frase que a pessoa lê.
pub(crate) fn explain(e: &anyhow::Error) -> String {
    let full = format!("{e:#}");
    if let Some((keys, why)) =
        (KNOWN.iter()).find(|(keys, _)| keys.iter().all(|k| full.contains(k)))
    {
        // O que o programa fazia, ou a folha em que parou, vem na frente.
        let top = e.to_string();
        let own = keys.iter().any(|k| top.contains(k)) || e.chain().count() == 1;
        return if own {
            (*why).to_owned()
        } else {
            format!("{top}: {why}")
        };
    }
    let disk = e.chain().find_map(|c| c.downcast_ref::<std::io::Error>());
    if let Some(why) = disk.and_then(file_trouble) {
        // O que o programa estava fazendo vem na frente, quando há.
        let top = e.to_string();
        let own = e.chain().count() > 1;
        return if own {
            format!("{top}. {why}")
        } else {
            why.to_owned()
        };
    }
    if e.chain().any(|c| c.is::<serde_json::Error>()) {
        let why = "O arquivo está danificado ou não é do tipo esperado.";
        return if e.chain().count() > 1 {
            format!("{e}. {why}")
        } else {
            why.to_owned()
        };
    }
    bare(&full)
}
#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::{Context, anyhow};
    #[test]
    fn errors_say_what_happened_and_what_to_do() {
        let say = |text: &str| explain(&anyhow!(text.to_owned()));
        assert!(
            say("ValueError: write 512 bytes failed: r=0").contains("conexão com a máquina caiu")
        );
        assert!(
            say("USBError: [Errno 13] Access denied (insufficient permissions)")
                .contains("Outro programa")
        );
        assert_eq!(
            say("ValueError: A máquina não encontrou as marcas de registro."),
            "A máquina não encontrou as marcas de registro."
        );
        // Sem explicação, o texto original continua.
        assert_eq!(say("KeyError: 'x9'"), "'x9'");
        assert_eq!(say("Margem inválida"), "Margem inválida");
        assert_eq!(say("RuntimeError"), "RuntimeError");
        let sheet = Err::<(), _>(anyhow!("TimeoutError: late")).context("Folha 2 de 3");
        assert!(explain(&sheet.unwrap_err()).starts_with("Folha 2 de 3: A máquina demorou"));
        let io = |kind| std::io::Error::from(kind);
        let gone = explain(&anyhow::Error::from(io(std::io::ErrorKind::NotFound)));
        assert!(gone.starts_with("O arquivo ou a pasta não existe") && !gone.contains("os error"));
        let full = Err::<(), _>(io(std::io::ErrorKind::StorageFull)).context("Salvando");
        assert_eq!(
            explain(&full.unwrap_err()),
            "Salvando. O disco está cheio. Libere espaço e tente de novo."
        );
        let bad = serde_json::from_str::<u8>("{").unwrap_err();
        assert!(explain(&bad.into()).contains("danificado"));
    }
}
