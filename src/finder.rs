// SPDX-License-Identifier: GPL-3.0-or-later
//! Buscar função: acha painéis, ferramentas e comandos pelo nome, sem abrir menus.
use super::*;
use crate::commands::Entry;
use crate::icons::{self, Icon};
use crate::motion;
use crate::theme::{self, t};
use egui::{Align2, Event, FontId, Key, Modifiers, Rect, Sense, pos2, vec2};

const ROW: f32 = 34.;

/// Outras palavras que as pessoas usam para a mesma função, sem acento.
const OTHER_WORDS: &[(&str, &str)] = &[
    (
        "Folha e base",
        "pagina papel tamanho medida suporte tapete esteira a4 carta margem",
    ),
    ("Grade e guias", "regua linhas snap prender"),
    ("Marcas e impressão", "registro imprimir recorte print cut"),
    ("Preenchimento", "cor pintar fundo gradiente padrao"),
    (
        "Papel de fundo",
        "padrao textura estampa digital imagem vincular dentro",
    ),
    (
        "Formas prontas",
        "estrela triangulo coracao flor seta engrenagem nuvem balao espiral moldura pontas lados",
    ),
    ("Contorno", "linha traco espessura borda cor"),
    ("Texto", "letra fonte escrever palavra"),
    ("Ajustes e sombra", "brilho contraste efeito imagem foto"),
    (
        "Posição e tamanho",
        "mover girar escala alinhar centralizar transformar",
    ),
    (
        "Combinar formas",
        "unir soldar subtrair intersecao cortar juntar",
    ),
    ("Borda paralela", "deslocar offset sangria contorno adesivo"),
    (
        "Repetir",
        "copias duplicar grade espelhar carimbar replicar",
    ),
    (
        "Nós e caminhos",
        "pontos editar curva vetor linha separar simplificar juntar fechar abrir",
    ),
    (
        "Configurações de ferramenta",
        "ajustes faca borracha caneta arco tamanho lamina",
    ),
    ("Vetorizar imagem", "tracar png jpg foto contorno converter"),
    ("Foto da folha", "camera scanner digitalizar"),
    ("Traço à mão e pontos", "caneta desenho hachura rascunho"),
    ("Camadas", "ordem ocultar bloquear objetos lista"),
    ("Encaixe e strass", "aninhar nesting aproveitar pedras"),
    (
        "Encaixe de Peças",
        "nesting aninhar economizar material arrumar extensao",
    ),
    (
        "Verificador de Corte",
        "conferir problema aberto fino repetido erro extensao",
    ),
    ("Dividir em folhas", "painel poster grande azulejo"),
    ("Dados variáveis", "nomes lote planilha csv lista"),
    ("Remover fundo", "recortar foto apagar transparente ia"),
    (
        "Enviar para a máquina",
        "cortar plotter cameo usb bluetooth lamina",
    ),
    ("Buscar função", "comando procurar achar"),
];

#[derive(Default)]
pub(crate) struct Finder {
    pub open: bool,
    /// O clique que abriu a busca não pode fechá-la.
    shown: bool,
    text: String,
    at: usize,
}
/// Minúsculas e sem acento, para "vetorizacao" achar "Vetorização".
pub(crate) fn plain(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' => 'a',
            'é' | 'ê' => 'e',
            'í' => 'i',
            'ó' | 'ô' | 'õ' => 'o',
            'ú' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}
/// Quanto menor, melhor. `None` quando falta alguma palavra.
fn score(entry: &Entry, words: &[String]) -> Option<usize> {
    let (name, group) = (plain(entry.name), plain(entry.group));
    let other = OTHER_WORDS
        .iter()
        .find(|(n, _)| *n == entry.name)
        .map_or("", |(_, words)| words);
    let mut total = 0;
    for (i, word) in words.iter().enumerate() {
        total += if i == 0 && name.starts_with(word.as_str()) {
            0
        } else if name.split([' ', '-']).any(|w| w.starts_with(word.as_str())) {
            1
        } else if name.contains(word.as_str()) {
            2
        } else if other.split(' ').any(|w| w.starts_with(word.as_str())) {
            3
        } else if group.contains(word.as_str()) {
            4
        } else {
            return None;
        };
    }
    Some(total)
}
fn search(entries: Vec<Entry>, text: &str) -> Vec<Entry> {
    let words: Vec<_> = text.split_whitespace().map(plain).collect();
    let mut found: Vec<_> = entries
        .into_iter()
        .filter_map(|e| Some((score(&e, &words)?, e)))
        .collect();
    found.sort_by_key(|(n, _)| *n);
    found.into_iter().map(|(_, e)| e).collect()
}

impl App {
    pub(crate) fn open_finder(&mut self) {
        self.finder = Finder {
            open: true,
            ..Default::default()
        };
    }
    pub(crate) fn finder_window(&mut self, ctx: &egui::Context) {
        if !self.finder.open {
            return;
        }
        // As setas e o Enter são da lista, não do campo.
        let [up, down, enter, escape] = ctx.input_mut(|i| {
            [Key::ArrowUp, Key::ArrowDown, Key::Enter, Key::Escape]
                .map(|k| i.consume_key(Modifiers::NONE, k))
        });
        let found = search(self.catalog(), &self.finder.text);
        let last = found.len().saturating_sub(1);
        let mut at = self.finder.at.min(last);
        if down {
            at = if at == last { 0 } else { at + 1 };
        }
        if up {
            at = at.checked_sub(1).unwrap_or(last);
        }
        let mut run = enter.then_some(at);
        let screen = ctx.screen_rect();
        let width = (screen.width() - 40.).min(480.);
        let high = (screen.height() - 190.).clamp(ROW * 3., ROW * 9.);
        let shown = egui::Area::new(egui::Id::new("buscar função"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos2(screen.center().x - width / 2., screen.top() + 84.))
            .constrain(false)
            .show(ctx, |ui| {
                let c = t(ui);
                egui::Frame::popup(ui.style())
                    .inner_margin(10)
                    .show(ui, |ui| {
                        ui.set_width(width - 20.);
                        let field = ui.add(
                            egui::TextEdit::singleline(&mut self.finder.text)
                                .hint_text("Buscar função, painel ou ferramenta")
                                .margin(egui::Margin::symmetric(10, 8))
                                .frame(false)
                                .font(FontId::proportional(15.))
                                .desired_width(f32::INFINITY),
                        );
                        field.request_focus();
                        if field.changed() {
                            at = 0;
                        }
                        ui.add_space(2.);
                        if found.is_empty() {
                            let size = vec2(ui.available_width(), ROW);
                            let (r, _) = ui.allocate_exact_size(size, Sense::hover());
                            ui.painter().text(
                                r.center(),
                                Align2::CENTER_CENTER,
                                "Nada com esse nome",
                                FontId::proportional(13.),
                                c.apoio,
                            );
                            return;
                        }
                        egui::ScrollArea::vertical()
                            .max_height(high)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 0.;
                                // O ponteiro só escolhe quando se mexe, para não brigar com as setas.
                                let moved = ui.input(|i| {
                                    i.events.iter().any(|e| matches!(e, Event::PointerMoved(_)))
                                });
                                for (i, e) in found.iter().enumerate() {
                                    let size = vec2(ui.available_width(), ROW);
                                    let (r, res) = ui.allocate_exact_size(size, Sense::click());
                                    if moved && res.hovered() {
                                        at = i;
                                    }
                                    if i == at && (up || down) {
                                        ui.scroll_to_rect(r, None);
                                    }
                                    row(ui, r, e, i == at);
                                    crate::help::info(&res, || {
                                        let kind = egui::WidgetType::Button;
                                        egui::WidgetInfo::selected(kind, e.enabled, i == at, e.name)
                                    });
                                    if res.clicked() {
                                        run = Some(i);
                                    }
                                }
                            });
                    });
            });
        self.finder.at = at;
        let outside = self.finder.shown && shown.response.clicked_elsewhere();
        self.finder.shown = true;
        if let Some(entry) = run.and_then(|i| found.get(i)) {
            if entry.enabled {
                self.finder.open = false;
                self.desktop.home = false;
                self.workspace.library = false;
                self.perform(entry.act);
            } else {
                self.message = format!("{} • selecione as peças antes", entry.name);
            }
        } else if escape || outside {
            self.finder.open = false;
        }
    }
}
fn row(ui: &egui::Ui, r: Rect, e: &Entry, on: bool) {
    let c = t(ui);
    let k = motion::fade(ui.ctx(), ui.id().with((e.group, e.name)), on);
    if k > 0. {
        let fill = c.tinta_ativa.gamma_multiply(k);
        ui.painter()
            .rect_filled(r.shrink2(vec2(0., 1.)), theme::RAIO, fill);
    }
    let ink = if e.enabled { c.tinta } else { c.apoio };
    let p = ui.painter();
    icons::paint(
        p,
        r.left_center() + vec2(18., 0.),
        17.,
        e.icon.unwrap_or(Icon::Right),
        ink,
    );
    let name = p.text(
        r.left_center() + vec2(38., 0.),
        Align2::LEFT_CENTER,
        e.name,
        FontId::proportional(13.5),
        ink,
    );
    let small = FontId::proportional(11.5);
    p.text(
        pos2(name.right() + 10., r.center().y + 0.5),
        Align2::LEFT_CENTER,
        e.group,
        small.clone(),
        c.apoio,
    );
    p.text(
        r.right_center() - vec2(10., 0.),
        Align2::RIGHT_CENTER,
        crate::keys::shown(&e.keys),
        small,
        c.apoio,
    );
}

#[test]
fn finder_reaches_every_section_and_runs_commands() {
    let mut app = App::default();
    let first = |app: &App, text: &str| search(app.catalog(), text).into_iter().next().unwrap();
    for s in &crate::sections::SECTIONS {
        assert!(
            search(app.catalog(), s.name)
                .iter()
                .any(|e| e.name == s.name && e.group == s.group),
            "{}",
            s.name
        );
    }
    assert_eq!(first(&app, "papel").name, "Papel de fundo");
    assert_eq!(first(&app, "tapete").name, "Folha e base");
    let known: Vec<_> = app.catalog().iter().map(|e| e.name).collect();
    for (name, words) in OTHER_WORDS {
        assert!(known.contains(name) && *words == plain(words), "{name}");
    }
    // Sem acento e com as palavras fora de ordem.
    assert_eq!(first(&app, "retangulo").name, "Retângulo");
    assert_eq!(first(&app, "arredondado ret").name, "Retângulo arredondado");
    assert!(search(app.catalog(), "xyzw").is_empty());
    let knife = first(&app, "faca");
    app.perform(knife.act);
    assert!(app.tool == Tool::Knife);
    // Unir pede peças escolhidas.
    assert!(!first(&app, "unir").enabled);
    let mut seen = std::collections::HashSet::new();
    for e in app.catalog() {
        assert!(seen.insert((e.group, e.name)), "{} · {}", e.group, e.name);
    }
}
#[test]
fn finder_answers_to_the_keyboard() {
    let mut app = App::default();
    let ctx = egui::Context::default();
    theme::style(&ctx);
    let frame = |app: &mut App, events: Vec<Event>| {
        let input = egui::RawInput {
            events,
            screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(1366., 768.))),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.render(ctx));
    };
    let press = |key, modifiers| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    frame(&mut app, vec![]);
    frame(
        &mut app,
        vec![press(Key::K, Modifiers::CTRL | Modifiers::SHIFT)],
    );
    assert!(app.finder.open);
    frame(&mut app, vec![]);
    frame(&mut app, vec![Event::Text("elipse".into())]);
    frame(&mut app, vec![press(Key::Enter, Modifiers::NONE)]);
    assert!(!app.finder.open && app.tool == Tool::Ellipse);
    // Esc fecha só a busca: a ferramenta e a seleção ficam.
    app.open_finder();
    frame(&mut app, vec![]);
    frame(&mut app, vec![press(Key::Escape, Modifiers::NONE)]);
    assert!(!app.finder.open && app.tool == Tool::Ellipse);
}
