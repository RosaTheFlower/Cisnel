// SPDX-License-Identifier: GPL-3.0-or-later
//! Todas as seções do inspetor: nome, grupo e ordem em um só lugar.
//! O rótulo é só para ler; quem identifica a seção é o par painel e chave.
use super::*;
use crate::icons::Icon;

pub(crate) struct Section {
    pub id: &'static str,
    pub panel: Panel,
    /// Distingue seções do mesmo painel.
    pub key: Option<&'static str>,
    pub name: &'static str,
    /// Nome embaixo do ícone.
    pub short: &'static str,
    pub group: &'static str,
    pub on_rail: bool,
    pub icon: Icon,
}
pub(crate) const CONTORNO: &str = "contorno";
pub(crate) const POR_COR: &str = "por_cor";
pub(crate) const COMBINAR: &str = "combinar";
pub(crate) const PARALELA: &str = "paralela";
pub(crate) const FOTO: &str = "foto";
pub(crate) const INFO: &str = "info";
pub(crate) const TRACO: &str = "traco";
pub(crate) const PAPEL: &str = "papel";
pub(crate) const FORMAS: &str = "formas";
pub(crate) const FERRAMENTA: &str = "ferramenta";
/// As utilidades usam o próprio nome como chave.
pub(crate) const CARTAO: &str = "Cartão com dobra";

#[allow(clippy::too_many_arguments)]
const fn on(
    id: &'static str,
    panel: Panel,
    key: Option<&'static str>,
    name: &'static str,
    short: &'static str,
    group: &'static str,
    icon: Icon,
) -> Section {
    Section {
        id,
        panel,
        key,
        name,
        short,
        group,
        on_rail: true,
        icon,
    }
}
/// Seção que só entra no índice quando há lugar. Sem ele, fica no botão Mais.
const fn extra(
    id: &'static str,
    panel: Panel,
    key: Option<&'static str>,
    names: [&'static str; 2],
    group: &'static str,
    icon: Icon,
) -> Section {
    let mut s = on(id, panel, key, names[0], names[1], group, icon);
    s.on_rail = false;
    s
}
const PAGINA: &str = "Página";
const APARENCIA: &str = "Aparência";
const FORMA: &str = "Forma";
const IMAGEM: &str = "Imagem";
const PRODUCAO: &str = "Produção";
pub(crate) const GROUPS: [&str; 5] = [PAGINA, APARENCIA, FORMA, IMAGEM, PRODUCAO];
use Panel::{
    Data, Design, Effects, Grid, Image, Layers, Marks, Media, Page, Paint, Paths, Pro, Replicate,
    Rhinestones, Text, Tiles, Utility, Warp,
};
#[rustfmt::skip]
pub(crate) static SECTIONS: [Section; 29] = [
    on("folha", Page, None, "Folha e base", "Folha", PAGINA, Icon::Sheet),
    on("grade", Grid, None, "Grade e guias", "Grade", PAGINA, Icon::Guides),
    on("marcas", Marks, None, "Marcas e impressão", "Marcas", PAGINA, Icon::Marks),
    on("cor", Paint, None, "Preenchimento", "Cor", APARENCIA, Icon::Fill),
    on("contorno", Paint, Some(CONTORNO), "Contorno", "Contorno", APARENCIA, Icon::Outline),
    on("papel_de_fundo", Paint, Some(PAPEL), "Papel de fundo", "Papel", APARENCIA, Icon::Texture),
    on("texto", Text, None, "Texto", "Texto", APARENCIA, Icon::Lettering),
    on("ajustes", Effects, None, "Ajustes e sombra", "Ajustes", APARENCIA, Icon::Adjust),
    extra("por_cor", Paint, Some(POR_COR), ["Selecionar pela cor", "Por cor"], APARENCIA, Icon::ByColor),
    on("posicao", Design, None, "Posição e tamanho", "Posição", FORMA, Icon::Position),
    on("formas", Design, Some(FORMAS), "Formas prontas", "Formas", FORMA, Icon::Star),
    on("combinar", Design, Some(COMBINAR), "Combinar formas", "Combinar", FORMA, Icon::Combine),
    on("paralela", Design, Some(PARALELA), "Borda paralela", "Borda", FORMA, Icon::Parallel),
    on("repetir", Replicate, None, "Repetir", "Repetir", FORMA, Icon::Repeat),
    on("nos", Paths, None, "Nós e caminhos", "Nós", FORMA, Icon::Nodes),
    on("ferramenta", Paths, Some(FERRAMENTA), "Configurações de ferramenta", "Ferramenta", FORMA, Icon::Tool),
    on("vetorizar", Image, None, "Vetorizar imagem", "Vetorizar", IMAGEM, Icon::Trace),
    on("foto", Image, Some(FOTO), "Foto da folha", "Foto", IMAGEM, Icon::Photo),
    on("info_foto", Image, Some(INFO), "Informações da foto", "Info", IMAGEM, Icon::Info),
    on("traco", Image, Some(TRACO), "Traço à mão e pontos", "Traço", IMAGEM, Icon::Sketch),
    on("camadas", Layers, None, "Camadas", "Camadas", PRODUCAO, Icon::Layers),
    on("encaixe", Pro, None, "Encaixe e strass", "Encaixe", PRODUCAO, Icon::Nest),
    on("cartao", Utility, Some(CARTAO), CARTAO, "Cartão", PRODUCAO, Icon::Card),
    on("mais", Utility, None, "Mais ferramentas", "Outras", PRODUCAO, Icon::Toolbox),
    extra("montagem", Media, None, ["Montagem da folha", "Montagem"], PRODUCAO, Icon::Mounting),
    extra("dividir", Tiles, None, ["Dividir em folhas", "Dividir"], PRODUCAO, Icon::Split),
    extra("dados", Data, None, ["Dados variáveis", "Dados"], PRODUCAO, Icon::Table),
    extra("strass", Rhinestones, None, ["Padrões de strass", "Strass"], PRODUCAO, Icon::Gems),
    extra("curvar", Warp, None, ["Curvar", "Curvar"], PRODUCAO, Icon::Bend),
];

/// Seção do painel e da chave. Uma utilidade sem seção própria pertence a "Mais ferramentas".
pub(crate) fn find(panel: Panel, key: Option<&str>) -> Option<&'static Section> {
    let exact = |key| SECTIONS.iter().find(|s| s.panel == panel && s.key == key);
    exact(key).or_else(|| {
        let tools = shell::utilities::SECTIONS;
        (panel == Utility && tools.iter().any(|t| Some(t.0) == key))
            .then(|| exact(None))
            .flatten()
    })
}
impl App {
    /// Seção aberta no inspetor. `None` só no Envio.
    pub(crate) fn section(&self) -> Option<&'static Section> {
        find(self.panel, self.desktop.section)
    }
    pub(crate) fn open_section(&mut self, s: &'static Section) {
        self.show_panel(s.panel, s.key);
    }
}

#[test]
fn sections_are_unique_and_reachable() {
    let ids: std::collections::BTreeSet<_> = SECTIONS.iter().map(|s| s.id).collect();
    assert_eq!(ids.len(), SECTIONS.len());
    assert_eq!(SECTIONS.iter().filter(|s| s.on_rail).count(), 23);
    for panel in tests::PANELS {
        assert_eq!(find(panel, None).is_some(), panel != Panel::Cut);
    }
    for g in GROUPS {
        // As seções de um grupo ficam juntas, na ordem da tela.
        let at: Vec<_> = (0..29).filter(|&i| SECTIONS[i].group == g).collect();
        assert_eq!(at.last().unwrap() - at[0] + 1, at.len(), "{g}");
    }
    assert!(find(Panel::Page, Some("inexistente")).is_none());
    let ctx = egui::Context::default();
    ui::style(&ctx);
    let mut app = App::default();
    let tools = shell::utilities::SECTIONS
        .iter()
        .map(|t| (Panel::Utility, Some(t.0)));
    for (panel, key) in SECTIONS.iter().map(|s| (s.panel, s.key)).chain(tools) {
        app.show_panel(panel, key);
        for _ in 0..2 {
            let _ = ctx.run(egui::RawInput::default(), |ctx| app.render(ctx));
        }
        assert!(app.panel == panel, "{key:?}");
        assert_eq!(app.desktop.section, key);
        assert!(app.desktop.inspector && app.section().is_some());
    }
}
