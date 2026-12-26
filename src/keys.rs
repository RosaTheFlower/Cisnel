// SPDX-License-Identifier: GPL-3.0-or-later
//! Teclas escolhidas pela pessoa. O programa inteiro conhece só as teclas de fábrica: aqui a
//! tecla apertada vira a de fábrica do mesmo comando, e os textos mostram a escolhida.
//! Também filtra o que se digita em campos de número.
use crate::commands;
use eframe::egui::{self, Event, Key, Modifiers};
use std::{cell::RefCell, collections::BTreeMap};

/// Comando → tecla escolhida. Vazio é sem tecla.
pub(crate) type Chosen = BTreeMap<String, String>;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Chord {
    pub m: Modifiers,
    pub key: Key,
}
/// Nomes que a tela usa no lugar dos do egui.
const NAMES: [(Key, &str); 14] = [
    (Key::ArrowLeft, "Seta esquerda"),
    (Key::ArrowRight, "Seta direita"),
    (Key::ArrowUp, "Seta para cima"),
    (Key::ArrowDown, "Seta para baixo"),
    (Key::OpenBracket, "["),
    (Key::CloseBracket, "]"),
    (Key::Backslash, "\\"),
    (Key::Equals, "="),
    (Key::Minus, "-"),
    (Key::Period, "."),
    (Key::Comma, ","),
    (Key::Semicolon, ";"),
    (Key::Slash, "/"),
    (Key::Delete, "Del"),
];
impl Chord {
    pub fn new(m: Modifiers, key: Key) -> Self {
        let m = Modifiers {
            alt: m.alt,
            ctrl: m.ctrl || m.command,
            shift: m.shift,
            ..Modifiers::NONE
        };
        Self { m, key }
    }
    pub fn name(self) -> String {
        let mut out = String::new();
        for (on, name) in [
            (self.m.ctrl, "Ctrl+"),
            (self.m.alt, "Alt+"),
            (self.m.shift, "Shift+"),
        ] {
            if on {
                out.push_str(name);
            }
        }
        let own = NAMES.iter().find(|(k, _)| *k == self.key);
        out + own.map_or(self.key.name(), |(_, n)| n)
    }
    pub fn read(text: &str) -> Option<Self> {
        let mut m = Modifiers::NONE;
        let mut rest = text;
        loop {
            if let Some(r) = rest.strip_prefix("Ctrl+") {
                (m.ctrl, rest) = (true, r);
            } else if let Some(r) = rest.strip_prefix("Alt+") {
                (m.alt, rest) = (true, r);
            } else if let Some(r) = rest.strip_prefix("Shift+") {
                (m.shift, rest) = (true, r);
            } else {
                break;
            }
        }
        let own = NAMES.iter().find(|(_, n)| *n == rest).map(|(k, _)| *k);
        let key = own.or_else(|| Key::ALL.iter().copied().find(|k| k.name() == rest))?;
        Some(Self { m, key })
    }
    /// Teclas que o sistema ou as janelas já usam.
    pub fn free(self) -> bool {
        let fixed = [Key::Escape, Key::Tab, Key::Enter, Key::Space];
        let clip = [Key::C, Key::X, Key::V];
        !fixed.contains(&self.key)
            && !(self.m.ctrl && !self.m.alt && !self.m.shift && clip.contains(&self.key))
            && !(self.m.alt && self.key == Key::F4)
    }
}
pub(crate) struct Row {
    pub group: &'static str,
    pub name: &'static str,
    /// Texto de fábrica, como aparece nos menus.
    pub usual: String,
    /// Só os comandos de uma combinação podem mudar.
    pub chord: Option<Chord>,
    /// Vale na aba Avançado, em vez do Desenhar.
    pub studio: bool,
}
impl Row {
    pub fn id(&self) -> String {
        let place = if self.studio { "avançado" } else { "desenhar" };
        format!("{place}/{}", self.name)
    }
    /// A tecla em uso. `None` quando a pessoa tirou.
    pub fn now(&self, chosen: &Chosen) -> Option<Chord> {
        match chosen.get(&self.id()) {
            Some(text) => Chord::read(text),
            None => self.chord,
        }
    }
    pub fn shown(&self, chosen: &Chosen) -> String {
        match chosen.get(&self.id()) {
            Some(text) => text.clone(),
            None => self.usual.clone(),
        }
    }
}
/// Todos os comandos com tecla, na ordem das listas.
pub(crate) fn rows() -> Vec<Row> {
    let row = |studio, group, name, usual: String| {
        let chord = Chord::read(&usual).filter(|c| c.free());
        Row {
            group,
            name,
            usual,
            chord,
            studio,
        }
    };
    let common = commands::COMMON
        .iter()
        .map(|(name, keys)| row(false, "Geral", *name, (*keys).to_owned()));
    let mut out: Vec<Row> = common.collect();
    for (group, rows) in commands::SHORTCUTS {
        for (name, m, k, _) in *rows {
            out.push(row(false, *group, *name, Chord::new(*m, *k).name()));
        }
    }
    for (name, keys) in crate::arte::shortcuts() {
        out.push(row(true, "Avançado", name, keys));
    }
    out
}
type Labels = BTreeMap<(bool, String), String>;
thread_local! {
    /// Texto de fábrica → texto de agora, para o Desenhar e o Avançado.
    static SHOWN: RefCell<(Chosen, bool, Labels)> = RefCell::default();
}
/// Prepara os textos do quadro. `studio` diz se a aba Avançado está aberta.
pub(crate) fn sync(chosen: &Chosen, studio: bool) {
    SHOWN.with_borrow_mut(|(old, tab, map)| {
        *tab = studio;
        if old != chosen {
            old.clone_from(chosen);
            *map = rows()
                .into_iter()
                .filter(|r| chosen.contains_key(&r.id()))
                .map(|r| ((r.studio, r.usual.clone()), r.shown(chosen)))
                .collect();
        }
    });
}
/// O texto da tecla para mostrar em menus e dicas.
pub(crate) fn shown(usual: &str) -> String {
    SHOWN.with_borrow(|(_, studio, map)| {
        if map.is_empty() {
            return usual.to_owned();
        }
        let of = |studio| map.get(&(studio, usual.to_owned()));
        // Comandos gerais valem nas duas abas.
        let found = of(*studio).or_else(|| studio.then(|| of(false)).flatten());
        found.cloned().unwrap_or_else(|| usual.to_owned())
    })
}
/// Dica no formato "Nome • Tecla".
pub(crate) fn tip(text: &str) -> String {
    match text.split_once(" • ") {
        Some((name, usual)) => match shown(usual) {
            keys if keys.is_empty() => name.to_owned(),
            keys => format!("{name} • {keys}"),
        },
        None => text.to_owned(),
    }
}
/// Troca as teclas apertadas pelas de fábrica do mesmo comando.
pub(crate) fn translate(events: &mut Vec<Event>, chosen: &Chosen, studio: bool, typing: bool) {
    if chosen.is_empty() {
        return;
    }
    let rows: Vec<_> = rows().into_iter().filter(|r| r.chord.is_some()).collect();
    // No Avançado valem primeiro as teclas dele, e depois as gerais.
    let near = |r: &&Row| r.studio == studio;
    let far = |r: &&Row| studio && !r.studio;
    events.retain_mut(|event| {
        let Event::Key { key, modifiers, .. } = event else {
            return true;
        };
        let pressed = Chord::new(*modifiers, *key);
        if typing && !pressed.m.ctrl && !pressed.m.alt {
            return true;
        }
        let want = |r: &&Row| r.now(chosen) == Some(pressed);
        let found = rows
            .iter()
            .filter(near)
            .find(want)
            .or_else(|| rows.iter().filter(far).find(want));
        if let Some(to) = found.and_then(|r| r.chord) {
            if to != pressed {
                *key = to.key;
                *modifiers = Modifiers {
                    command: to.m.ctrl,
                    ..to.m
                };
            }
            return true;
        }
        // A tecla de fábrica de um comando que mudou não faz mais nada.
        !rows
            .iter()
            .any(|r| (r.studio == studio || studio) && r.chord == Some(pressed))
    });
}
/// Dá a tecla ao comando e a tira de quem a usava. Devolve o nome de quem ficou sem.
pub(crate) fn assign(chosen: &mut Chosen, id: &str, chord: Option<Chord>) -> Option<&'static str> {
    let rows = rows();
    let me = rows.iter().find(|r| r.id() == id)?;
    let mut lost = None;
    if let Some(chord) = chord {
        for other in rows.iter().filter(|r| r.studio == me.studio) {
            if other.id() != id && other.now(chosen) == Some(chord) {
                chosen.insert(other.id(), String::new());
                lost = Some(other.name);
            }
        }
    }
    if chord == me.chord {
        chosen.remove(id);
    } else {
        chosen.insert(id.to_owned(), chord.map_or_else(String::new, Chord::name));
    }
    lost
}
/// Em um campo de número só entram algarismos, sinal e separador.
pub(crate) fn numbers_only(ctx: &egui::Context, events: &mut Vec<Event>) {
    let Some(id) = ctx.memory(|m| m.focused()) else {
        return;
    };
    // O egui guarda assim o texto de um campo de número em edição.
    let Some(text) = ctx.data(|d| d.get_temp::<String>(id)) else {
        return;
    };
    let comma = text.contains(',');
    let clean = |s: &mut String| {
        s.retain(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-'));
        if !comma {
            *s = s.replace(',', ".");
        }
    };
    events.retain_mut(|event| match event {
        Event::Text(s) | Event::Paste(s) | Event::Ime(egui::ImeEvent::Commit(s)) => {
            clean(s);
            !s.is_empty()
        }
        _ => true,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(text: &str) -> Vec<Event> {
        let c = Chord::read(text).unwrap();
        vec![Event::Key {
            key: c.key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: c.m,
        }]
    }
    fn after(chosen: &Chosen, studio: bool, text: &str) -> Option<String> {
        let mut events = press(text);
        translate(&mut events, chosen, studio, false);
        events.first().map(|e| match e {
            Event::Key { key, modifiers, .. } => Chord::new(*modifiers, *key).name(),
            _ => unreachable!(),
        })
    }
    #[test]
    fn names_are_read_back_and_rows_are_unique() {
        let mut seen = std::collections::HashSet::new();
        let mut used = std::collections::HashSet::new();
        for r in rows() {
            assert!(seen.insert(r.id()), "{} repetido", r.id());
            if let Some(c) = r.chord {
                assert_eq!(Chord::read(&c.name()), Some(c));
                assert!(used.insert((r.studio, c.name())), "{} em dois", c.name());
            }
        }
        assert!(rows().iter().filter(|r| r.chord.is_some()).count() > 90);
    }
    #[test]
    fn a_new_key_runs_the_command_and_the_old_one_rests() {
        let mut chosen = Chosen::new();
        assert_eq!(after(&chosen, false, "R").as_deref(), Some("R"));
        let id = "desenhar/Retângulo";
        assert_eq!(assign(&mut chosen, id, Chord::read("Q")), None);
        assert_eq!(after(&chosen, false, "Q").as_deref(), Some("R"));
        assert_eq!(after(&chosen, false, "R"), None);
        // Uma tecla em uso sai do outro comando, que fica sem.
        assert_eq!(assign(&mut chosen, id, Chord::read("E")), Some("Elipse"));
        assert_eq!(after(&chosen, false, "E").as_deref(), Some("R"));
        // Voltar à de fábrica apaga a escolha.
        assign(&mut chosen, id, Chord::read("R"));
        assert!(!chosen.contains_key(id));
        // A aba Avançado tem as teclas dela, e as gerais continuam valendo.
        let mut chosen = Chosen::new();
        assign(&mut chosen, "desenhar/Salvar", Chord::read("Ctrl+Alt+S"));
        assert_eq!(
            after(&chosen, true, "Ctrl+Alt+S").as_deref(),
            Some("Ctrl+S")
        );
        assert_eq!(after(&chosen, true, "B").as_deref(), Some("B"));
        sync(&chosen, false);
        assert_eq!(tip("Salvar • Ctrl+S"), "Salvar • Ctrl+Alt+S");
        assert_eq!(tip("Abrir • Ctrl+O"), "Abrir • Ctrl+O");
        sync(&Chosen::new(), false);
    }
    #[test]
    fn letters_never_enter_a_number() {
        let ctx = egui::Context::default();
        let mut value = 5_f64;
        let mut id = None;
        let mut frame = |events: Vec<Event>, focus: bool| {
            let mut raw = egui::RawInput {
                events,
                ..Default::default()
            };
            numbers_only(&ctx, &mut raw.events);
            let left = raw.events.len();
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let r = ui.add(egui::DragValue::new(&mut value));
                    if focus {
                        r.request_focus();
                    }
                    id = Some(r.id);
                });
            });
            left
        };
        frame(vec![], true);
        frame(vec![], false);
        assert_eq!(frame(vec![Event::Text("a".into())], false), 0);
        assert_eq!(frame(vec![Event::Text("7".into())], false), 1);
        assert_eq!(frame(vec![Event::Paste("x,2kg".into())], false), 1);
        assert!(value > 5. && value.fract() > 0.1, "{value}");
    }
}
