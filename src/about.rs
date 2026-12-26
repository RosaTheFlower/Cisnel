// SPDX-License-Identifier: GPL-3.0-or-later
//! Janelas da Ajuda: Primeiros passos e Sobre, com créditos e licenças dentro do programa.
use super::*;
use crate::shell::edit_sections::{choice, push, title};
use crate::theme;
use crate::ui::{heading, note};
use egui::{RichText, Ui, vec2};
use std::sync::OnceLock;

const AVISOS: &str = include_str!("../licencas/AVISOS.txt");
const CREDITOS: &str = include_str!("../CREDITOS.md");
const TERMOS: &str = include_str!("../TERMOS.md");
/// Onde está o código desta versão. Quem distribuir uma versão mudada define `CISNEL_FONTE`.
const FONTE: &str = "https://github.com/RosaTheFlower/Cisnel";
pub(crate) fn source() -> &'static str {
    option_env!("CISNEL_FONTE")
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(FONTE)
}

/// Letras por linha na aba Licenças: cabe em uma janela de 780 de largura.
const COLUNAS: usize = 96;

/// Os textos em linhas curtas. São milhares, por isso a tela monta só as visíveis.
fn linhas() -> &'static [String] {
    static LINHAS: OnceLock<Vec<String>> = OnceLock::new();
    LINHAS.get_or_init(|| quebrar(&avisos()))
}
/// O pacote portátil traz a licença do próprio Python incluído.
fn avisos() -> String {
    match crate::components::text("python/LICENSE.txt") {
        Some(python) => format!("{AVISOS}\n\npython/LICENSE.txt (do pacote)\n\n{python}"),
        None => AVISOS.into(),
    }
}
fn quebrar(text: &str) -> Vec<String> {
    let mut out = vec![];
    for line in text.lines().map(|l| l.replace('\t', "    ")) {
        let mut row = String::new();
        let mut count = 0;
        for word in line.trim_end().split_inclusive(' ') {
            let size = word.chars().count();
            if count > 0 && count + size > COLUNAS {
                out.push(std::mem::take(&mut row));
                count = 0;
            }
            row += word;
            count += size;
        }
        out.push(row);
    }
    out
}

/// Tira as marcas do Markdown. Cada linha de tabela vira uma frase, com o nome na frente.
pub(crate) fn simples(text: &str) -> Vec<(bool, String)> {
    let mut out = vec![];
    let mut head: Vec<String> = vec![];
    for line in text.lines().filter(|l| !l.starts_with("```")) {
        let line = sem_links(line).replace("**", "").replace('`', "");
        let Some(row) = line.strip_prefix('|') else {
            head.clear();
            let name = line.trim_start_matches('#');
            if !line.is_empty() {
                out.push((name.len() < line.len(), name.trim().to_owned()));
            }
            continue;
        };
        let cells: Vec<_> = row.split('|').map(|c| c.trim().to_owned()).collect();
        if head.is_empty() {
            head = cells;
        } else if !cells[0].starts_with("--") {
            let rest = cells
                .iter()
                .zip(&head)
                .skip(1)
                .filter(|(c, _)| !c.is_empty());
            let rest: Vec<_> = rest.map(|(c, h)| format!("{h}: {c}")).collect();
            out.push((false, format!("• {}. {}.", cells[0], rest.join(". "))));
        }
    }
    out
}
/// `[nome](endereço)` vira o nome, com o endereço ao lado quando é da internet.
fn sem_links(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some((before, after)) = rest.split_once('[') {
        let Some((name, (url, tail))) = after
            .split_once("](")
            .and_then(|(name, x)| Some((name, x.split_once(')')?)))
        else {
            break;
        };
        out += before;
        out += name;
        if url.starts_with("http") {
            out += &format!(" ({url})");
        }
        rest = tail;
    }
    out + rest
}

fn programa(ui: &mut Ui) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(48., 48.), egui::Sense::hover());
        crate::logo::paint(ui.painter(), r);
        ui.vertical(|ui| {
            let name = concat!("Cisnel ", env!("CARGO_PKG_VERSION"));
            ui.label(RichText::new(name).font(theme::titulo(20.)));
            ui.label("Editor vetorial e de corte, em português.");
        });
    });
    ui.add_space(4.);
    ui.label("Copyright © 2026 Rosa (RosaTheFlower).");
    ui.label("Software livre, licença GPL-3.0 ou posterior, sem garantia. O módulo de comunicação com a máquina usa a GPL-2.0 ou posterior.");
    ui.label("Programa independente. O Cisnel não tem vínculo com os fabricantes das máquinas. Nomes de máquinas e de formatos são de seus donos e aparecem só para indicar compatibilidade.");
    ui.label("Antes de produzir, confira medidas, força e lâmina em um corte de teste.");
    title(ui, "Código-fonte");
    let url = source();
    ui.horizontal(|ui| {
        ui.add(egui::Label::new(url).truncate());
        if ui.link("Copiar endereço").clicked() {
            ui.ctx().copy_text(url.into());
        }
    });
}

impl App {
    pub(crate) fn about_windows(&mut self, ctx: &egui::Context) {
        self.first_steps(ctx);
        if !self.desktop.about {
            return;
        }
        let screen = ctx.screen_rect();
        let open = crate::dialog::show(ctx, "Sobre o Cisnel", 640., |ui| {
            let id = ui.make_persistent_id("aba do sobre");
            let mut tab = ui.data_mut(|d| d.get_temp::<usize>(id)).unwrap_or(0);
            let names = [
                (0, "Programa"),
                (3, "Termos"),
                (1, "Créditos"),
                (2, "Licenças"),
            ];
            choice(ui, &mut tab, &names);
            ui.data_mut(|d| d.insert_temp(id, tab));
            ui.separator();
            let height = (screen.height() - 150.).clamp(200., 380.);
            ui.allocate_ui(vec2(640., height), |ui| {
                ui.set_min_height(height);
                self.about_tab(ui, tab);
            });
        });
        self.desktop.about = open;
    }
    fn about_tab(&mut self, ui: &mut Ui, tab: usize) {
        let area = egui::ScrollArea::vertical()
            .id_salt(tab)
            .auto_shrink([false, false]);
        match tab {
            0 => {
                area.show(ui, programa);
            }
            1 | 3 => {
                let text = if tab == 1 { CREDITOS } else { TERMOS };
                area.show(ui, |ui| {
                    for (head, text) in simples(text) {
                        if head {
                            heading(ui, &text);
                        } else {
                            ui.label(text);
                        }
                    }
                    crate::theme::follow_focus(ui);
                });
            }
            _ => {
                ui.horizontal(|ui| {
                    if push(ui, "Salvar em arquivo…", true, vec2(150., 28.)).clicked() {
                        self.run(save_notices);
                    }
                    note(
                        ui,
                        "Licença do programa, créditos e textos de cada componente.",
                    );
                });
                let font = egui::FontId::monospace(11.);
                let height = ui.fonts(|f| f.row_height(&font));
                ui.spacing_mut().item_spacing.y = 1.;
                let rows = linhas();
                area.show_rows(ui, height, rows.len(), |ui, range| {
                    for row in &rows[range] {
                        let text = RichText::new(row).font(font.clone());
                        ui.add(egui::Label::new(text).extend());
                    }
                });
            }
        }
    }
    fn first_steps(&mut self, ctx: &egui::Context) {
        let wheel = if self.settings.wheel_zoom {
            "Roda para zoom, Ctrl + roda para mover na vertical."
        } else {
            "Roda para mover na vertical, Ctrl + roda para zoom no cursor."
        };
        if !self.desktop.help {
            return;
        }
        self.desktop.help = crate::dialog::show(ctx, "Primeiros passos", 460., |ui| {
            for (head, lines) in [
                (
                    "Selecionar",
                    &[
                        "V seleciona e A edita os pontos. O botão direito mostra os comandos da peça.",
                        "Os quadrados da seleção ajustam o tamanho. Arraste o ponto redondo para girar.",
                    ][..],
                ),
                (
                    "Andar pela tela",
                    &[
                        wheel,
                        "Arraste com o botão do meio para mover a tela. Shift + roda move na horizontal. Pressione 0 para enquadrar.",
                    ],
                ),
                (
                    "Várias pranchetas e imagens",
                    &[
                        "Extensões → Mapa de Pranchetas cria e arruma páginas do mesmo projeto.",
                        "A aba Avançado pinta e edita imagens em camadas, embaixo das peças.",
                    ],
                ),
                (
                    "Conferir e economizar",
                    &[
                        "Extensões → Verificador de Corte acha contornos abertos e partes finas demais.",
                        "Extensões → Encaixe de Peças arruma os desenhos para gastar menos folha.",
                    ],
                ),
                (
                    "Preparar e guardar",
                    &[
                        "As seções à direita ajustam a página, a arte e a produção.",
                        "Salve em .cisnel. Confira o desenho importado antes de enviar.",
                    ],
                ),
            ] {
                title(ui, head);
                for line in lines {
                    ui.label(*line);
                }
            }
        });
    }
}
fn save_notices(app: &mut App) -> Result<()> {
    if let Some(path) = rfd::FileDialog::new()
        .set_file_name("Cisnel-avisos.txt")
        .add_filter("Texto", &["txt"])
        .save_file()
    {
        fs::write(&path, avisos())?;
        app.message = "Avisos salvos".into();
    }
    Ok(())
}

#[test]
fn notices_carry_every_licence_text() -> Result<()> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let plain = |s: &str| s.replace('\r', "").trim().to_owned();
    let notices = plain(AVISOS);
    let mut files = vec![root.join("LICENSE"), root.join("CREDITOS.md")];
    for folder in ["licencas", "dicionarios"] {
        for item in fs::read_dir(root.join(folder))? {
            let path = item?.path();
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            if name != "AVISOS.txt" && (name.ends_with(".txt") || name.ends_with(".md")) {
                files.push(path);
            }
        }
    }
    for file in files {
        let text = plain(&fs::read_to_string(&file)?);
        assert!(
            !text.is_empty() && notices.contains(&text),
            "Rode licencas/gerar.py: {file:?}"
        );
    }
    // Nenhuma palavra some ao quebrar as linhas, e nenhuma linha estoura a janela.
    let words = |s: &str| s.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
    assert_eq!(words(&linhas().join("\n")), words(AVISOS));
    for row in linhas() {
        assert!(
            row.chars().count() <= COLUNAS + 1 || !row.trim().contains(' '),
            "{row}"
        );
    }
    // Os créditos aparecem sem marcas de Markdown.
    for (_, line) in simples(CREDITOS).into_iter().chain(simples(TERMOS)) {
        assert!(
            !["**", "](", "`", "|", "#"].iter().any(|m| line.contains(m)),
            "{line}"
        );
    }
    Ok(())
}
