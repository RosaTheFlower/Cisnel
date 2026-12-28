// SPDX-License-Identifier: GPL-3.0-or-later
//! Áreas de corte: retângulos na folha com velocidade, força, passadas, lâmina e ferramenta
//! próprias. Elas vivem na memória, por arquivo aberto e por prancheta. Só um trabalho que
//! vai para a fila leva as áreas junto, dentro de [`Setup`].
use super::*;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Menor lado de uma área, em mm.
pub(crate) const LEAST: f64 = 3.;
const UNDOS: usize = 60;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct CutArea {
    /// O nome dela na tela: Área 1, Área 2. A cor vem dele.
    pub number: u32,
    pub min: Pt,
    pub max: Pt,
    /// A área só pega as peças desta ação. Uma caneta não herda a força de um corte.
    pub action: Action,
    pub holder: u8,
    pub auto: bool,
    pub knife: Knife,
    pub smart: Smart,
    pub blade: u8,
    #[serde(serialize_with = "crate::speed::save")]
    pub speed: f64,
    pub pressure: u8,
    pub passes: u8,
}
impl CutArea {
    fn new(number: u32, b: Bounds, s: &Stage) -> Self {
        Self {
            number,
            min: b.min,
            max: b.max,
            action: s.action,
            holder: s.holder,
            auto: s.auto,
            knife: s.knife,
            smart: s.smart,
            blade: s.blade,
            speed: s.speed,
            pressure: s.pressure,
            passes: s.passes,
        }
    }
    pub fn rect(&self) -> Bounds {
        Bounds {
            min: self.min,
            max: self.max,
        }
    }
    fn apply(&self, s: &mut Stage) {
        s.area = Some(self.number);
        s.holder = self.holder;
        s.auto = self.auto;
        s.knife = self.knife;
        s.smart = self.smart;
        s.blade = self.blade;
        s.speed = self.speed;
        s.pressure = self.pressure;
        s.passes = self.passes;
    }
    fn fit(&mut self, model: &str) {
        self.pressure = self.pressure.min(force_max(model));
        self.speed = self.speed.min(speed_max(model));
    }
    /// Troca de ação ou de suporte volta para a ferramenta comum, como nos ajustes gerais.
    pub fn plain_tool(&mut self) {
        self.knife = Knife::Standard;
        self.auto = self.action == Action::Cut && self.holder == 1;
    }
}
/// Um valor estragado em um arquivo não pode virar corte com os ajustes gerais.
pub(super) fn validate(doc: &Doc, setup: &Setup) -> Result<()> {
    let mut numbers = BTreeSet::new();
    for area in &setup.areas {
        let mut stage = setup.current(doc);
        stage.action = area.action;
        area.apply(&mut stage);
        let sound = (0..2).all(|i| {
            area.min[i].is_finite() && area.max[i].is_finite() && area.min[i] < area.max[i]
        });
        ensure!(
            sound
                && numbers.insert(area.number)
                && area.action != Action::Print
                && stage.valid_tool()
                && stage.valid_settings(),
            "A Área {} tem um valor fora do limite. Confira em Áreas de corte.",
            area.number
        );
    }
    Ok(())
}
/// A área de uma peça: a mais nova entre as que têm o centro dela.
fn owner(areas: &[CutArea], s: &Shape) -> Option<usize> {
    let at = s.bbox().center();
    areas
        .iter()
        .rposition(|a| a.action == s.action && a.rect().contains(at))
}
type Group<'a> = (Stage, Vec<(&'a Shape, &'a Path)>);

/// Separa as peças das áreas. Em cada etapa saem primeiro as áreas, da mais nova para a mais
/// antiga, e por último o que ficou fora delas. Nenhum caminho entra ou sai do trabalho.
pub(super) fn split<'a>(doc: &'a Doc, config: &Setup, groups: Vec<Group<'a>>) -> Vec<Group<'a>> {
    let place: HashMap<_, _> = output::cut_paths(doc)
        .into_iter()
        .enumerate()
        .map(|(i, (_, p))| (std::ptr::from_ref(p), i))
        .collect();
    let mut owners = HashMap::new();
    let mut out = Vec::with_capacity(groups.len() + config.areas.len());
    let mut groups = groups.into_iter().peekable();
    while let Some(first) = groups.next() {
        let base = first.0.clone();
        let mut lane = vec![first];
        while let Some(next) = groups.next_if(|(s, _)| s.source == base.source) {
            lane.push(next);
        }
        let mut inside = vec![vec![]; config.areas.len()];
        let mut rest: Vec<Group> = vec![];
        for (stage, mut paths) in lane {
            // Duas linhas iguais podem cair em áreas diferentes. A repetida sai antes disso.
            if config.deduplicate_cuts && stage.action == Action::Cut && paths.len() > 1 {
                coincident_cuts::retain_unique(&mut paths);
            }
            let none = paths.is_empty();
            paths.retain(|&(s, p)| {
                let found = *owners
                    .entry(std::ptr::from_ref(s))
                    .or_insert_with(|| owner(&config.areas, s));
                if let Some(i) = found {
                    inside[i].push((s, p));
                }
                found.is_none()
            });
            // Uma etapa vazia desde o começo segue adiante, para o envio avisar.
            if none || !paths.is_empty() {
                rest.push((stage, paths));
            }
        }
        let start = out.len();
        for (area, mut paths) in config.areas.iter().zip(inside).rev() {
            if paths.is_empty() {
                continue;
            }
            paths.sort_by_key(|(_, p)| place.get(&std::ptr::from_ref(*p)));
            let mut stage = base.clone();
            // Do perfil do suporte ficam só os cantos, que a área não muda.
            if stage.action == Action::Cut
                && let Some(Some(profile)) = config
                    .holder_profiles
                    .get(usize::from(area.holder.wrapping_sub(1)))
            {
                profile.apply(&mut stage);
            }
            area.apply(&mut stage);
            out.push((stage, paths));
        }
        out.extend(rest);
        for (i, (stage, _)) in out[start..].iter_mut().enumerate() {
            stage.pause_before = base.pause_before && i == 0;
        }
    }
    out
}
/// Liga a pausa quando uma área pede outra ferramenta, ou outra profundidade em lâmina
/// manual, no mesmo suporte. Entre etapas comuns a pausa continua sendo escolha da pessoa.
pub(super) fn pause_for_tools(groups: &mut [Group]) {
    let mut tools = [None; 2];
    for (i, (stage, paths)) in groups.iter_mut().enumerate() {
        if paths.is_empty() || !(1..=2).contains(&stage.holder) {
            continue;
        }
        if i > 0 && stage.pause_before {
            tools = [None; 2];
        }
        let (need, mine) = (stage.tool(), stage.area.is_some());
        let slot = usize::from(stage.holder - 1);
        if tools[slot].is_some_and(|(t, theirs)| t != need && (mine || theirs)) {
            stage.pause_before = true;
            tools = [None; 2];
        }
        tools[slot] = Some((need, mine));
    }
}
/// O que cada área pegou, para a folha e o painel.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Seen {
    pub pieces: BTreeMap<u32, usize>,
    /// Peças que estavam marcadas para o outro suporte.
    pub moved: BTreeMap<u32, usize>,
    /// Quantas vezes o corte para, para trocar ou regular a lâmina.
    pub stops: usize,
}
/// Caminhos de cada área e a conta das peças. `config` já leva as áreas.
pub(crate) fn owned<'a>(doc: &'a Doc, config: &Setup) -> (Vec<(u32, &'a Path)>, Seen) {
    let mut seen = Seen::default();
    let mut paths = vec![];
    let mut known = std::collections::HashSet::new();
    for (i, (stage, group)) in source_groups(doc, config).into_iter().enumerate() {
        seen.stops += usize::from(i > 0 && stage.pause_before);
        let Some(number) = stage.area else {
            continue;
        };
        for (s, p) in group {
            paths.push((number, p));
            if known.insert(std::ptr::from_ref(s)) {
                *seen.pieces.entry(number).or_default() += 1;
                let other = s.send_holder != 0 && s.send_holder != stage.holder;
                *seen.moved.entry(number).or_default() += usize::from(other);
            }
        }
    }
    (paths, seen)
}
/// Uma área nova. Ela nasce com os valores que as peças dali já teriam, para criar uma área
/// não mudar nada no corte antes de a pessoa mexer nela.
pub(crate) fn born(doc: &Doc, config: &Setup, number: u32, b: Bounds) -> CutArea {
    let mut general = config.clone();
    general.areas.clear();
    let inside = |s: &Shape| b.contains(s.bbox().center());
    let stage = source_groups(doc, &general)
        .into_iter()
        .find(|(_, paths)| paths.iter().any(|(s, _)| inside(s)))
        .map(|(stage, _)| stage);
    let stage = stage.unwrap_or_else(|| {
        let mut s = general.current(doc);
        if s.action == Action::Cut
            && let Some(Some(p)) = general
                .holder_profiles
                .get(usize::from(s.holder.wrapping_sub(1)))
        {
            p.apply(&mut s);
            s.auto &= autoblade(&general.model);
        }
        s
    });
    CutArea::new(number, b, &stage)
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Grab {
    New,
    Move,
    /// Uma das oito alças.
    Side(usize),
}
/// O arraste em curso, no lado que a pessoa vê, que com o espelhamento é o da máquina.
#[derive(Clone, Copy, Debug)]
pub(super) struct Drag {
    pub grab: Grab,
    pub from: Pt,
    pub was: Bounds,
    /// O passo de desfazer deste arraste já foi guardado.
    pub kept: bool,
}
type Lists = BTreeMap<u32, Vec<CutArea>>;
/// As áreas de um arquivo aberto, separadas pelo número fixo de cada prancheta.
#[derive(Default)]
pub(crate) struct Areas {
    /// O modo de edição está aberto.
    pub open: bool,
    on: BTreeSet<u32>,
    lists: Lists,
    /// Prancheta e número da área escolhida.
    picked: Option<(u32, u32)>,
    pub(super) drag: Option<Drag>,
    pub seen: Seen,
    pub(super) panel: Option<egui::Rect>,
    /// Passos de desfazer, com o tamanho do histórico do desenho na hora.
    undo: Vec<(usize, Lists)>,
    redo: Vec<(usize, Lists)>,
}
impl Areas {
    pub fn list(&self, board: u32) -> &[CutArea] {
        self.lists.get(&board).map_or(&[], Vec::as_slice)
    }
    pub fn is_on(&self, board: u32) -> bool {
        self.on.contains(&board)
    }
    pub fn turn(&mut self, board: u32, on: bool) {
        if on {
            self.on.insert(board);
        } else {
            self.on.remove(&board);
        }
    }
    /// As áreas que valem no corte. Desligadas, nenhuma.
    pub fn live(&self, board: u32) -> &[CutArea] {
        if self.is_on(board) {
            self.list(board)
        } else {
            &[]
        }
    }
    pub fn picked(&self, board: u32) -> Option<&CutArea> {
        let (b, n) = self.picked?;
        (self.list(board).iter()).find(|a| b == board && a.number == n)
    }
    pub fn pick(&mut self, board: u32, number: Option<u32>) {
        self.picked = number.map(|n| (board, n));
    }
    pub(super) fn picked_mut(&mut self, board: u32) -> Option<&mut CutArea> {
        let (b, n) = self.picked?;
        let list = self.lists.get_mut(&board).filter(|_| b == board)?;
        list.iter_mut().find(|a| a.number == n)
    }
    /// A de cima no ponto, que é a que vale ali.
    pub fn at(&self, board: u32, at: Pt) -> Option<u32> {
        (self.list(board).iter().rev())
            .find(|a| a.rect().contains(at))
            .map(|a| a.number)
    }
    pub(super) fn next(&self, board: u32) -> u32 {
        1 + (self.list(board).iter().map(|a| a.number))
            .max()
            .unwrap_or(0)
    }
    pub(super) fn push(&mut self, board: u32, area: CutArea) {
        self.pick(board, Some(area.number));
        self.lists.entry(board).or_default().push(area);
    }
    pub(super) fn remove_picked(&mut self, board: u32) {
        if let Some(n) = self.picked(board).map(|a| a.number)
            && let Some(list) = self.lists.get_mut(&board)
        {
            list.retain(|a| a.number != n);
        }
        self.picked = None;
    }
    pub fn close(&mut self) {
        self.open = false;
        self.picked = None;
        self.drag = None;
    }
    /// Uma prancheta apagada leva as áreas dela, porque o número pode voltar em uma nova.
    pub fn prune(&mut self, doc: &Doc) {
        if self.lists.is_empty() && self.on.is_empty() {
            return;
        }
        let ids: BTreeSet<_> = (0..doc.board_count()).map(|i| doc.board_id(i)).collect();
        if (self.lists.keys().chain(&self.on)).all(|id| ids.contains(id)) {
            return;
        }
        self.on.retain(|id| ids.contains(id));
        self.lists.retain(|id, _| ids.contains(id));
        self.undo.clear();
        self.redo.clear();
    }
    /// Leva todas para os limites do modelo escolhido.
    pub fn fit(&mut self, model: &str) {
        let old = self.undo.iter_mut().chain(&mut self.redo).map(|u| &mut u.1);
        for lists in old.chain([&mut self.lists]) {
            lists
                .values_mut()
                .flatten()
                .for_each(|area| area.fit(model));
        }
    }
    pub(super) fn keep(&mut self, mark: usize) {
        self.redo.clear();
        if self.undo.last().map(|u| &u.1) != Some(&self.lists) {
            self.undo.push((mark, self.lists.clone()));
        }
        if self.undo.len() > UNDOS {
            self.undo.remove(0);
        }
    }
    /// Se o próximo passo é das áreas: só com o modo aberto e sem mudança mais nova no desenho.
    pub fn turnable(&self, back: bool, mark: usize) -> bool {
        let next = if back { &self.undo } else { &self.redo };
        self.open && next.last().is_some_and(|u| u.0 >= mark)
    }
    pub(super) fn step(&mut self, back: bool) {
        let (from, to) = if back {
            (&mut self.undo, &mut self.redo)
        } else {
            (&mut self.redo, &mut self.undo)
        };
        if let Some((mark, lists)) = from.pop() {
            to.push((mark, std::mem::replace(&mut self.lists, lists)));
        }
        self.drag = None;
    }
}
impl Setup {
    /// Os mesmos ajustes sem as áreas.
    pub(super) fn general(&self) -> Self {
        Self {
            areas: vec![],
            ..self.clone()
        }
    }
    pub(super) fn fit_areas(&mut self) {
        let model = self.model.clone();
        self.areas.iter_mut().for_each(|area| area.fit(&model));
    }
}
impl App {
    /// Número fixo da prancheta em uso.
    pub(crate) fn sheet_id(&self) -> u32 {
        self.doc.board_id(self.doc.board())
    }
    /// As áreas que valem agora. Na Cricut os valores são escolhidos no Design Space, então
    /// elas esperam a volta de outra máquina.
    pub(crate) fn live_areas(&self) -> &[CutArea] {
        if self.on_cricut() {
            return &[];
        }
        self.areas.live(self.sheet_id())
    }
    /// Os ajustes que valem no corte: os gerais e, ligadas, as áreas desta prancheta.
    pub(crate) fn send_setup(&self) -> std::borrow::Cow<'_, Setup> {
        use std::borrow::Cow;
        match self.live_areas() {
            [] => Cow::Borrowed(&self.fleet.setup),
            areas => Cow::Owned(Setup {
                areas: areas.to_vec(),
                ..self.fleet.setup.clone()
            }),
        }
    }
    /// Outras folhas, como painéis e montagem, não têm onde pôr as áreas desta.
    pub(crate) fn areas_stay(&self) -> Result<()> {
        ensure!(
            self.live_areas().is_empty(),
            "Há áreas de corte ligadas nesta prancheta, e elas não passam para as folhas divididas. Desligue as áreas em Enviar para continuar."
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(x: f64, y: f64, side: f64) -> Shape {
        let b = Bounds::between([x, y], [x + side, y + side]);
        Shape::new("Peça", vec![b.rect()], INK)
    }
    /// Três peças em uma folha de 200 mm: em cima, no meio e embaixo.
    fn sheet() -> App {
        let mut app = App::default();
        app.doc = Doc {
            size: [200.; 2],
            speed: 10.,
            pressure: 12,
            passes: 1,
            blade: 2,
            shapes: vec![
                square(10., 10., 20.),
                square(80., 80., 20.),
                square(150., 150., 20.),
            ],
            ..Default::default()
        };
        app.saved = app.doc.clone();
        app.fleet.setup.model = "Cameo5_Alpha".into();
        app.fleet.setup.mat = "cameo_12x12".into();
        app.panel = Panel::Cut;
        app
    }
    fn put(app: &mut App, min: Pt, max: Pt, change: impl Fn(&mut CutArea)) -> u32 {
        app.add_area(Bounds { min, max });
        let board = app.sheet_id();
        let area = app.areas.picked_mut(board).unwrap();
        change(area);
        area.number
    }
    fn plan(app: &App) -> Result<Job> {
        let batch = app.batch();
        job(&batch.doc, &batch.setup, true)
    }
    type Values = (Option<u32>, u8, f64, u8, u8, usize);
    fn values(job: &Job) -> Vec<Values> {
        (job.stages.iter())
            .map(|op| {
                let s = &op.stage;
                (
                    s.area,
                    s.pressure,
                    s.speed,
                    s.passes,
                    s.blade,
                    op.paths.len(),
                )
            })
            .collect()
    }
    /// Todos os caminhos, na ordem do desenho, para ver se algum sumiu ou se repetiu.
    fn cuts(job: &Job) -> Vec<String> {
        let mut out: Vec<_> = (job.stages.iter().flat_map(|op| &op.paths))
            .map(|p| format!("{p:?}"))
            .collect();
        out.sort();
        out
    }
    fn simulate(job: Job) -> Result<()> {
        if std::path::Path::new("target/plotter-libs/usb").exists() {
            let made = run_job(job)?;
            assert!(made.contains("linha"), "{made}");
        }
        Ok(())
    }

    #[test]
    fn areas_that_are_off_change_nothing() -> Result<()> {
        let mut app = sheet();
        app.fleet.setup.deduplicate_cuts = true;
        app.fleet.setup.inner_first = true;
        app.doc.shapes[0].send_outline = true;
        app.doc.shapes[2].send_outline = true;
        let plain = serde_json::to_vec(&plan(&app)?)?;
        let batch = serde_json::to_vec(&app.batch())?;
        let time = preview_seconds(&app.cut_document(), &app.send_setup());
        put(&mut app, [0.; 2], [50.; 2], |a| a.speed = 3.);
        put(&mut app, [60.; 2], [120.; 2], |a| a.passes = 4);
        assert_eq!(serde_json::to_vec(&plan(&app)?)?, plain);
        assert_eq!(serde_json::to_vec(&app.batch())?, batch);
        let (doc, setup) = app.stage_view();
        assert_eq!(preview_seconds(&doc, &setup), time);
        assert!(!String::from_utf8(batch)?.contains("areas"));
        // Ligadas e com valores iguais aos gerais, o corte também sai igual.
        let mut same = sheet();
        let before = cuts(&plan(&same)?);
        put(&mut same, [0.; 2], [200.; 2], |_| {});
        same.areas.turn(1, true);
        let made = plan(&same)?;
        assert_eq!((cuts(&made), made.stages.len()), (before, 1));
        assert_eq!(values(&made)[0], (Some(1), 12, 10., 1, 2, 3));
        Ok(())
    }
    #[test]
    fn each_area_has_its_values_and_every_path_is_cut_once() -> Result<()> {
        let mut app = sheet();
        let before = cuts(&plan(&app)?);
        put(&mut app, [0.; 2], [50.; 2], |a| {
            (a.speed, a.pressure) = (0.5, 40);
        });
        put(&mut app, [60.; 2], [120.; 2], |a| {
            (a.speed, a.passes, a.blade) = (30., 3, 7);
        });
        app.areas.turn(1, true);
        let made = plan(&app)?;
        assert_eq!(
            values(&made),
            [
                (Some(2), 12, 30., 3, 7, 1),
                (Some(1), 40, 0.5, 1, 2, 1),
                (None, 12, 10., 1, 2, 1),
            ]
        );
        assert_eq!(cuts(&made), before);
        // Com AutoBlade a máquina ajusta a profundidade, e não há pausa.
        assert!(made.stages.iter().all(|op| !op.stage.pause_before));
        assert!(made.stages[0].stage.describe().starts_with("Área 2 • "));
        // A prévia, o tempo e as passadas seguem o mesmo plano.
        let (doc, setup) = app.stage_view();
        assert_eq!(preview_passes(&doc, &setup).len(), 5);
        let time = 80. / 5. + 3. * 80. / 300. + 80. / 100.;
        assert!((preview_seconds(&doc, &setup) - time).abs() < 1e-9);
        assert_eq!(travel_mm(&doc, &setup), 400.);
        drop((doc, setup));
        simulate(made)?;
        // O mesmo com espelhamento e com marcas de registro.
        app.fleet.setup.mirror_x = true;
        assert_eq!(values(&plan(&app)?)[0].2, 30.);
        simulate(plan(&app)?)?;
        app.doc.marks = true;
        app.doc.registration_settings.four = true;
        app.doc.shapes[0].translate([30., 40.]);
        app.doc.shapes[2].translate([-20., -40.]);
        simulate(plan(&app)?)
    }
    #[test]
    fn the_centre_decides_and_the_newest_area_wins() -> Result<()> {
        let mut app = sheet();
        // O centro da primeira peça é (20, 20). Na borda ela já é da área.
        put(&mut app, [20.; 2], [60.; 2], |a| a.passes = 2);
        app.areas.turn(1, true);
        assert_eq!(values(&plan(&app)?)[0].5, 1);
        app.doc.shapes[0].translate([-0.01, 0.]);
        assert_eq!(values(&plan(&app)?).len(), 1);
        app.doc.shapes[0].translate([0.01, 0.]);
        // Só o canto da peça na área não basta, e ela nunca é partida.
        put(&mut app, [92.; 2], [130.; 2], |a| a.passes = 9);
        assert!(!values(&plan(&app)?).iter().any(|v| v.3 == 9));
        // Uma por cima da outra: vale a mais nova.
        put(&mut app, [0.; 2], [120.; 2], |a| a.passes = 5);
        let made = values(&plan(&app)?);
        assert_eq!(made[0], (Some(3), 12, 10., 5, 2, 2));
        assert_eq!(made.len(), 2);
        // Uma caneta na mesma área não recebe a força do corte.
        app.doc.shapes[0].action = Action::Draw;
        assert_eq!(values(&plan(&app)?)[0].5, 1);
        app.fleet.setup.action = Action::Draw;
        assert_eq!(values(&plan(&app)?), [(None, 12, 10., 1, 2, 1)]);
        Ok(())
    }
    #[test]
    fn the_area_wins_over_stage_holder_and_profile() -> Result<()> {
        let mut app = sheet();
        app.doc.shapes[1].layer = 2;
        app.doc.shapes[2].layer = 2;
        app.doc.shapes[2].send_holder = 2;
        let setup = &mut app.fleet.setup;
        setup.split_current(&app.doc, GroupBy::Layer);
        setup.stages[1].speed = 4.;
        let mut profile = HolderProfile::from(&setup.stages[0]);
        (profile.speed, profile.corners) = (6., true);
        setup.holder_profiles[0] = Some(profile);
        // A área nova pega o valor que já valia ali, que é o do perfil.
        put(&mut app, [60.; 2], [190.; 2], |_| {});
        app.areas.turn(1, true);
        assert_eq!(app.areas.picked(1).unwrap().speed, 6.);
        app.areas.picked_mut(1).unwrap().speed = 21.;
        let made = plan(&app)?;
        assert_eq!(
            values(&made),
            [(None, 12, 6., 1, 2, 1), (Some(1), 12, 21., 1, 2, 2)]
        );
        // As duas peças da área saem juntas pelo suporte dela, com os cantos do perfil.
        assert!(made.stages[1].stage.holder == 1 && made.stages[1].stage.corners);
        let batch = app.batch();
        let (_, seen) = owned(&batch.doc, &batch.setup);
        assert_eq!((seen.pieces[&1], seen.moved[&1]), (2, 1));
        simulate(made)?;
        // Uma etapa desligada continua fora do corte, com ou sem área.
        app.fleet.setup.stages[1].disabled = true;
        assert_eq!(values(&plan(&app)?), [(None, 12, 6., 1, 2, 1)]);
        // Etapas que repetem linhas continuam recusadas.
        app.fleet.setup.stages[1].disabled = false;
        app.fleet.setup.stages[0].layer = None;
        assert!(format!("{:#}", plan(&app).err().unwrap()).contains("repete linhas"));
        Ok(())
    }
    #[test]
    fn a_blade_set_by_hand_pauses_the_cut() -> Result<()> {
        let mut app = sheet();
        app.fleet.setup.auto = false;
        put(&mut app, [0.; 2], [50.; 2], |a| a.blade = 6);
        app.areas.turn(1, true);
        let made = plan(&app)?;
        assert_eq!(values(&made)[0].4, 6);
        assert!(!made.stages[0].stage.pause_before && made.stages[1].stage.pause_before);
        let batch = app.batch();
        assert_eq!(owned(&batch.doc, &batch.setup).1.stops, 1);
        simulate(made)?;
        assert_eq!(plan(&app)?.parts().len(), 2);
        // Mesma profundidade, nenhuma pausa. No outro suporte, também não.
        app.areas.picked_mut(1).unwrap().blade = 2;
        assert_eq!(plan(&app)?.parts().len(), 1);
        let area = app.areas.picked_mut(1).unwrap();
        (area.blade, area.holder) = (6, 2);
        assert_eq!(plan(&app)?.parts().len(), 1);
        simulate(plan(&app)?)?;
        // Avançar o material e parar no meio não combinam.
        app.areas.picked_mut(1).unwrap().holder = 1;
        app.fleet.setup.finishing.feed = true;
        assert!(plan(&app).is_err());
        Ok(())
    }
    #[test]
    fn repeated_lines_stay_cut_once_across_areas() -> Result<()> {
        let mut app = sheet();
        // A borda da primeira peça se repete em outra, que tem uma linha longe e outro centro.
        let twin = app.doc.shapes[0].paths[0].clone();
        let far = Bounds::between([100., 20.], [120., 30.]).rect();
        app.doc
            .shapes
            .push(Shape::new("Dupla", vec![twin, far], INK));
        assert_eq!(cuts(&plan(&app)?).len(), 5);
        app.fleet.setup.deduplicate_cuts = true;
        let before = cuts(&plan(&app)?);
        assert_eq!(before.len(), 4);
        put(&mut app, [0.; 2], [40.; 2], |a| a.passes = 2);
        put(&mut app, [50., 0.], [130., 50.], |a| a.passes = 3);
        app.areas.turn(1, true);
        assert_eq!(cuts(&plan(&app)?), before);
        app.fleet.setup.inner_first = true;
        app.fleet.setup.optimize_travel = true;
        assert_eq!(cuts(&plan(&app)?), before);
        Ok(())
    }
    #[test]
    fn joined_borders_are_split_by_area() -> Result<()> {
        let mut app = sheet();
        for s in &mut app.doc.shapes {
            s.send_outline = true;
        }
        // Sem áreas, as três bordas viram uma peça só.
        assert_eq!(app.cut_document().shapes.len(), 1);
        let before = cuts(&plan(&app)?);
        put(&mut app, [140.; 2], [190.; 2], |a| a.speed = 2.);
        app.areas.turn(1, true);
        let made = plan(&app)?;
        assert_eq!(cuts(&made), before);
        let lots: Vec<_> = values(&made).iter().map(|v| (v.0, v.2, v.5)).collect();
        assert_eq!(lots, [(Some(1), 2., 1), (None, 10., 2)]);
        // Duas peças encostadas têm uma borda só, e ela não é partida entre as áreas.
        app.doc.shapes[1].translate([60., 70.]);
        assert_eq!(cuts(&plan(&app)?).len(), 2);
        Ok(())
    }
    #[test]
    fn a_weaker_machine_limits_the_areas() -> Result<()> {
        let mut app = sheet();
        put(&mut app, [0.; 2], [50.; 2], |a| {
            (a.speed, a.pressure) = (30., 40);
        });
        app.areas.turn(1, true);
        simulate(plan(&app)?)?;
        app.fleet.setup.model = "Cameo3".into();
        // Sem o ajuste, o envio recusa e diz qual área.
        let refused = format!("{:#}", plan(&app).err().unwrap());
        assert!(refused.contains("Área 1"), "{refused}");
        app.machine_changed();
        let area = app.areas.picked(1).unwrap();
        assert_eq!((area.speed, area.pressure), (10., 33));
        simulate(plan(&app)?)?;
        // Desfazer uma mudança antiga não traz de volta um valor acima do limite.
        app.areas.open = true;
        app.keep_areas();
        app.areas.picked_mut(1).unwrap().speed = 1.;
        app.history(true);
        assert_eq!(app.areas.list(1)[0].speed, 10.);
        Ok(())
    }
    #[test]
    fn a_cricut_leaves_the_areas_aside_and_gives_them_back() -> Result<()> {
        let mut app = sheet();
        put(&mut app, [0.; 2], [50.; 2], |a| a.speed = 3.);
        app.areas.turn(1, true);
        let before = serde_json::to_value(plan(&app)?)?;
        app.areas.open = true;
        app.fleet.setup.model = "Cricut_Joy".into();
        app.machine_changed();
        app.follow_mat();
        assert!(!app.areas.open && !app.areas_mode());
        assert!(app.batch().setup.areas.is_empty() && app.areas_stay().is_ok());
        assert_eq!(app.areas.list(1).len(), 1);
        app.fleet.setup.model = "Cameo5_Alpha".into();
        app.machine_changed();
        app.fleet.setup.mat = "cameo_12x12".into();
        assert_eq!(serde_json::to_value(plan(&app)?)?, before);
        Ok(())
    }
    #[test]
    fn the_queue_keeps_its_areas() -> Result<()> {
        let mut app = sheet();
        put(&mut app, [0.; 2], [50.; 2], |a| {
            (a.speed, a.passes) = (0.3, 2);
        });
        app.areas.turn(1, true);
        let expected = serde_json::to_value(plan(&app)?)?;
        app.fleet.batches.push(app.batch());
        // O que muda depois no projeto não muda o que já está na fila.
        app.areas.turn(1, false);
        app.remove_area();
        let same = |list: &[Batch]| -> Result<()> {
            assert_eq!(list[0].setup.areas.len(), 1);
            let job = job(&list[0].doc, &list[0].setup, true)?;
            assert_eq!(serde_json::to_value(job)?, expected);
            Ok(())
        };
        same(&app.fleet.batches)?;
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("fila.srqueue");
        queue_file::save(&path, &app.fleet.batches)?;
        same(&queue_file::load(&path)?)?;
        // Uma versão sem áreas espera uma lista e recusa o arquivo, em vez de cortar errado.
        let bytes = fs::read(&path)?;
        assert!(serde_json::from_slice::<Vec<serde_json::Value>>(&bytes).is_err());
        // Valores estragados não passam, nem na fila nem na recuperação.
        for (key, bad) in [("passes", 0), ("holder", 3), ("pressure", 90)] {
            let mut file: serde_json::Value = serde_json::from_slice(&bytes)?;
            file["with_areas"][0]["setup"]["areas"][0][key] = bad.into();
            fs::write(&path, serde_json::to_vec(&file)?)?;
            assert!(queue_file::load(&path).is_err(), "{key}");
            let list: Vec<Batch> = serde_json::from_value(file["with_areas"].take())?;
            assert!(validate_recovery(&list).is_err(), "{key}");
        }
        // Sem áreas o arquivo continua igual ao de antes, uma lista.
        app.fleet.batches[0].setup.areas.clear();
        queue_file::save(&path, &app.fleet.batches)?;
        assert_eq!(fs::read(&path)?[0], b'[');
        Ok(())
    }
    #[test]
    fn nothing_is_kept_in_the_project() -> Result<()> {
        let mut app = sheet();
        let clean = output::encode(&app.doc, output::PROJECT_EXT, 300)?;
        put(&mut app, [0.; 2], [50.; 2], |a| a.passes = 2);
        app.areas.turn(1, true);
        assert!(app.doc == app.saved && app.undo.is_empty());
        assert_eq!(output::encode(&app.doc, output::PROJECT_EXT, 300)?, clean);
        let setup = serde_json::to_string(&app.fleet.setup)?;
        assert!(!setup.contains("areas"));
        let preset = serde_json::to_string(&CutPreset::capture(&app.doc, &app.send_setup()))?;
        assert!(!preset.contains("areas"));
        Ok(())
    }
    #[test]
    fn other_files_and_boards_start_without_areas() -> Result<()> {
        let mut app = sheet();
        put(&mut app, [0.; 2], [50.; 2], |a| a.passes = 2);
        app.areas.turn(1, true);
        // Sair do Enviar e voltar mantém.
        app.panel = Panel::Page;
        app.panel = Panel::Cut;
        assert_eq!(app.areas.live(1).len(), 1);
        // Outra aba não herda, e a volta encontra tudo.
        app.new_design();
        assert!(app.areas.list(1).is_empty() && !app.areas.is_on(1));
        app.activate(0);
        assert_eq!(app.areas.live(1).len(), 1);
        // Outra prancheta também não.
        let blank = crate::boards::Sheet::blank([200.; 2]);
        let second = app.doc.add_board(blank.clone(), String::new())?;
        app.doc.use_board(second);
        assert!(app.areas.live(app.sheet_id()).is_empty());
        let id = app.sheet_id();
        app.areas.turn(id, true);
        put(&mut app, [0.; 2], [50.; 2], |_| {});
        assert_eq!(app.areas.live(id).len(), 1);
        // Apagada, ela não deixa as áreas para uma nova com o mesmo número.
        app.doc.remove_board(second);
        app.areas.prune(&app.doc);
        let again = app.doc.add_board(blank, String::new())?;
        app.doc.use_board(again);
        assert_eq!(app.sheet_id(), id);
        assert!(app.areas.list(id).is_empty() && !app.areas.is_on(id));
        app.doc.use_board(0);
        assert_eq!(app.areas.live(1).len(), 1);
        // Abrir o mesmo arquivo de novo começa vazio e desligado.
        let doc = app.doc.clone();
        app.reset(doc, None);
        assert!(app.areas.list(1).is_empty() && !app.areas.is_on(1) && !app.areas.open);
        Ok(())
    }
    #[test]
    fn the_test_and_split_sheets_never_use_areas() -> Result<()> {
        let mut app = sheet();
        put(&mut app, [0.; 2], [200.; 2], |a| {
            (a.passes, a.pressure) = (7, 33);
        });
        app.areas.turn(1, true);
        app.stage.sample = Some(crate::send_stage::Sample {
            form: crate::send_stage::Form::Square,
            at: [10.; 2],
            size: 20.,
        });
        let batch = app.stage_batch();
        assert!(batch.setup.areas.is_empty());
        let made = job(&batch.doc, &batch.setup, true)?;
        assert_eq!(values(&made), [(None, 12, 10., 1, 2, 1)]);
        app.stage.sample = None;
        assert_eq!(app.stage_batch().setup.areas.len(), 1);
        // Painéis e montagem têm outras folhas: o programa avisa, e a fila fica como estava.
        let pages = vec![("A".to_owned(), app.doc.clone())];
        assert!(app.enqueue_panels(pages.clone()).is_err());
        assert!(app.fleet.batches.is_empty());
        app.areas.turn(1, false);
        app.enqueue_panels(pages)?;
        assert!(app.fleet.batches[0].setup.areas.is_empty());
        Ok(())
    }
    #[test]
    fn areas_undo_apart_from_the_drawing() {
        let mut app = sheet();
        app.areas.open = true;
        put(&mut app, [0.; 2], [50.; 2], |_| {});
        app.checkpoint();
        app.doc.speed = 3.;
        assert!(app.can_step(true));
        // O desenho mudou por último, então volta primeiro.
        app.history(true);
        assert_eq!((app.doc.speed, app.areas.list(1).len()), (10., 1));
        app.history(true);
        assert!(app.areas.list(1).is_empty());
        app.history(false);
        assert_eq!(app.areas.list(1).len(), 1);
        // Com o modo fechado, Desfazer volta a ser só do desenho.
        app.areas.close();
        app.history(true);
        assert_eq!(app.areas.list(1).len(), 1);
    }
}
