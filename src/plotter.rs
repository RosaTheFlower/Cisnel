// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
#[path = "coincident_cuts.rs"]
mod coincident_cuts;
#[path = "cut_areas.rs"]
mod cut_areas;
#[path = "cut_areas_ui.rs"]
mod cut_areas_ui;
pub(crate) use cut_areas::Areas;
#[path = "device_status.rs"]
mod device_status;
#[path = "guide.rs"]
mod guide;
#[path = "holder_profile.rs"]
mod holder_profile;
#[path = "queue_file.rs"]
mod queue_file;
#[path = "send_panel.rs"]
mod send_panel;
pub(crate) use queue_file::validate_recovery;
#[path = "queue_history.rs"]
mod queue_history;
use queue_history::Finish;
#[path = "queue_lanes.rs"]
mod queue_lanes;
#[path = "queue_target.rs"]
mod queue_target;
#[path = "queue_view.rs"]
mod queue_view;
#[path = "tile_queue.rs"]
mod tile_queue;
use crate::shell::edit_sections::{amount, bar, choice, dropdown, push, share, title};
use crate::smart_cut::{Knife, Smart};
use crate::ui::{heading, note};
use serde::{Deserialize, Serialize};
use std::{io::Write, process::Stdio, thread::JoinHandle};

pub const MODELS: &[&str] = &[
    "Cameo",
    "Cameo2",
    "Cameo3",
    "Cameo4",
    "Cameo4_Plus",
    "Cameo4_Pro",
    "Cameo5",
    "Cameo5_Plus",
    "Cameo5_Alpha",
    "Cameo5_Alpha_Plus",
    "Cameo_Pro_MK-II",
    "Portrait",
    "Portrait2",
    "Portrait3",
    "Portrait4",
    "Cricut_Joy",
    "Cricut_Joy_Xtra",
    "Cricut_Explore",
    "Cricut_Maker",
];
/// Máquinas que só recebem o trabalho pelo programa do fabricante. Veja `cricut.rs`.
pub fn cricut(model: &str) -> bool {
    model.starts_with("Cricut")
}
/// Traço entre as marcas, antes do primeiro modelo de cada uma.
pub(crate) fn brand_line(ui: &mut egui::Ui, model: &str) {
    let before = MODELS.iter().take_while(|m| **m != model).last();
    if before.is_some_and(|m| cricut(m) != cricut(model)) {
        ui.separator();
    }
}
/// Ligações com a máquina: o nome no driver e o da tela.
const LINKS: [(&str, &str); 4] = [
    ("Sim", "Simular"),
    ("USB", "USB"),
    ("BLE", "BLE"),
    ("RFCOMM", "RFCOMM"),
];
/// Nome do modelo para a tela: `Cameo5_Alpha` vira "Cameo 5 Alpha".
pub fn model_name(model: &str) -> String {
    let mut name = String::new();
    for c in model.chars() {
        if c.is_ascii_digit() && name.ends_with(|p: char| p.is_ascii_alphabetic()) {
            name.push(' ');
        }
        name.push(if c == '_' { ' ' } else { c });
    }
    name
}
/// Modelos com leitura de quatro marcas de registro.
pub fn four_marks(model: &str) -> bool {
    matches!(
        model,
        "Cameo5_Alpha" | "Cameo5_Alpha_Plus" | "Cameo_Pro_MK-II"
    )
}
/// Modelos em que a máquina ajusta sozinha a profundidade da AutoBlade.
pub fn autoblade(model: &str) -> bool {
    !matches!(model, "Cameo" | "Cameo2" | "Portrait")
}
/// Maior força que o modelo aceita.
pub fn force_max(model: &str) -> u8 {
    // Na Cricut a força é escolhida no outro programa, e o valor do projeto fica como está.
    if model.starts_with("Cameo5_Alpha") || cricut(model) {
        40
    } else {
        33
    }
}
/// Maior velocidade do modelo. Cada número vale perto de 1 cm por segundo.
pub fn speed_max(model: &str) -> f64 {
    let fast = ["Cameo4", "Cameo5", "Cameo_Pro", "Cricut"];
    if fast.iter().any(|m| model.starts_with(m)) {
        crate::speed::MOST
    } else {
        10.
    }
}
/// Largura em que o carro da máquina alcança, em mm.
pub fn reach(model: &str) -> f64 {
    match model {
        "Portrait" => 206.,
        "Portrait2" | "Portrait3" => 203.,
        "Portrait4" => 216.,
        "Cameo" | "Cameo2" => 304.,
        "Cameo4_Plus" | "Cameo5_Plus" | "Cameo5_Alpha_Plus" => 372.,
        "Cameo4_Pro" => 600.,
        "Cameo_Pro_MK-II" => 609.,
        "Cameo5" | "Cameo5_Alpha" => 330.2,
        "Cricut_Joy" => 114.3,
        "Cricut_Joy_Xtra" => 215.9,
        _ => 304.8,
    }
}
pub const MATS: &[(&str, &str)] = &[
    ("cameo_12x12", "Cameo • 12 × 12"),
    ("cameo_12x24", "Cameo • 12 × 24"),
    ("cameo_plus_15x15", "Cameo Plus • 15 × 15"),
    ("cameo_pro_24x24", "Cameo Pro • 24 × 24"),
    ("portrait_8x12", "Portrait • 8 × 12"),
    ("portrait_8_5x12", "Portrait • 8,5 × 12"),
    ("joy_4_5x6_5", "Joy • 4,5 × 6,5"),
    ("joy_4_5x12", "Joy • 4,5 × 12"),
    ("joy_xtra_8_5x12", "Joy Xtra • 8,5 × 12"),
    ("cricut_12x12", "Cricut • 12 × 12"),
    ("cricut_12x24", "Cricut • 12 × 24"),
    ("no_mat", "Sem base"),
];
/// Se a base serve na máquina.
pub fn mat_serves(model: &str, mat: &str) -> bool {
    let own = match model {
        "Cricut_Joy" => mat.starts_with("joy_4"),
        "Cricut_Joy_Xtra" => mat.starts_with("joy_xtra"),
        _ if cricut(model) => mat.starts_with("cricut"),
        _ => mat.starts_with("cameo") || mat.starts_with("portrait"),
    };
    own || mat == "no_mat"
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Setup {
    pub link: String,
    pub address: String,
    pub model: String,
    pub mat: String,
    pub action: Action,
    pub auto: bool,
    pub corners: bool,
    /// Lâmina especial da ação Cortar.
    #[serde(default)]
    pub knife: Knife,
    #[serde(default)]
    pub smart: Smart,
    /// A base acompanha o modelo e o tamanho da mídia.
    #[serde(default)]
    pub auto_mat: bool,
    #[serde(default)]
    pub finishing: Finishing,
    #[serde(default)]
    pub layer: Option<u32>,
    #[serde(default)]
    pub color: Option<Color>,
    #[serde(default)]
    pub by_line: bool,
    #[serde(default)]
    inner_first: bool,
    #[serde(default)]
    optimize_travel: bool,
    #[serde(default)]
    deduplicate_cuts: bool,
    #[serde(default)]
    pub(crate) mirror_x: bool,
    #[serde(default)]
    stages: Vec<Stage>,
    #[serde(default)]
    holder_profiles: [Option<HolderProfile>; 2],
    /// Áreas ligadas, só em um trabalho pronto para enviar ou para a fila. As do projeto
    /// aberto ficam em [`Areas`] e não são gravadas.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    areas: Vec<cut_areas::CutArea>,
}
impl Default for Setup {
    fn default() -> Self {
        Self {
            link: "Sim".into(),
            address: String::new(),
            model: "Cameo4".into(),
            mat: MATS[0].0.into(),
            action: Action::Cut,
            auto: true,
            corners: false,
            knife: Knife::Standard,
            smart: Smart::default(),
            auto_mat: true,
            finishing: Default::default(),
            color: None,
            by_line: false,
            inner_first: false,
            optimize_travel: false,
            deduplicate_cuts: false,
            mirror_x: false,
            stages: vec![],
            holder_profiles: Default::default(),
            layer: None,
            areas: vec![],
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Batch {
    pub name: String,
    pub doc: Doc,
    pub setup: Setup,
}
enum QueueEdit {
    Up,
    Down,
    Duplicate,
    Remove,
}
impl QueueEdit {
    fn apply(self, queue: &mut Vec<Batch>, i: usize) {
        if i >= queue.len() {
            return;
        }
        match self {
            Self::Up if i > 0 => queue.swap(i, i - 1),
            Self::Down if i + 1 < queue.len() => queue.swap(i, i + 1),
            Self::Duplicate => {
                let mut copy = queue[i].clone();
                copy.name.push_str(" (cópia)");
                queue.insert(i + 1, copy);
            }
            Self::Remove => {
                queue.remove(i);
            }
            _ => {}
        }
    }
}
type DeviceList = Vec<(String, String)>;
#[derive(Default)]
pub struct Fleet {
    pub setup: Setup,
    devices: DeviceList,
    scan: Option<(String, JoinHandle<Result<DeviceList>>)>,
    diagnostic: String,
    status_task: Option<JoinHandle<Result<String>>>,
    status_key: String,
    status_text: String,
    preview_step: usize,
    pub(crate) selection_only: bool,
    runs: Vec<Run>,
    history: queue_history::History,
    /// Último resultado, à vista no Enviar até a pessoa fechar.
    outcome: Option<Outcome>,
    pub batches: Vec<Batch>,
}
/// Como um trabalho terminou.
#[derive(Clone)]
pub(crate) struct Outcome {
    pub failed: bool,
    pub text: String,
    /// Nome, máquina e material.
    pub job: String,
}
struct Run {
    device: String,
    label: String,
    task: JoinHandle<Result<Finish>>,
}
impl Fleet {
    pub fn busy(&self) -> bool {
        !self.runs.is_empty() || self.status_task.as_ref().is_some_and(|t| !t.is_finished())
    }
    pub(crate) fn launch(
        &mut self,
        ctx: &egui::Context,
        batch: Batch,
        simulate: bool,
    ) -> Result<()> {
        self.dispatch(ctx, &[batch], simulate)
    }
    fn prepare(
        &self,
        list: &[Batch],
        simulate: bool,
        ordered: bool,
    ) -> Result<Vec<(String, String, Job)>> {
        ensure!(
            !list.is_empty(),
            "A fila está vazia. Adicione um trabalho antes de enviar."
        );
        ensure!(
            simulate || !self.status_task.as_ref().is_some_and(|t| !t.is_finished()),
            "O programa está falando com a máquina. Espere um instante e tente de novo."
        );
        let mut devices = std::collections::HashSet::new();
        let mut plan = Vec::with_capacity(list.len());
        for (i, b) in list.iter().enumerate() {
            let payload = job(&b.doc, &b.setup, simulate)
                .with_context(|| format!("Trabalho {} • {}", i + 1, b.name))?;
            let address = payload.address.to_ascii_uppercase();
            let device = match payload.link.as_str() {
                "Sim" => format!("Sim {} {}", i + 1, b.name),
                "USB" => format!("USB {address}"),
                _ => format!("Bluetooth {}", address.replace(['-', ':'], "")),
            };
            if !simulate {
                ensure!(
                    (ordered || devices.insert(device.clone()))
                        && !self.runs.iter().any(|r| r.device == device),
                    "A máquina {device} já tem um trabalho em andamento ou aparece duas vezes na fila. Espere terminar ou use Enviar por máquina."
                );
            }
            let label = format!(
                "{} • {}{} • {}",
                b.name,
                model_name(&b.setup.model),
                match payload.link.as_str() {
                    "Sim" => "",
                    "USB" => " por USB",
                    _ => " por Bluetooth",
                },
                b.doc.material
            );
            let label = if b.setup.mirror_x {
                format!("{label} • Espelhado")
            } else {
                label
            };
            let label = match b.setup.areas.len() {
                0 => label,
                n => format!("{label} • {}", cut_areas_ui::lit(n)),
            };
            plan.push((device, label, payload));
        }
        Ok(plan)
    }
    fn dispatch(&mut self, ctx: &egui::Context, list: &[Batch], simulate: bool) -> Result<()> {
        self.dispatch_mode(ctx, list, simulate, false)
    }
    fn dispatch_mode(
        &mut self,
        ctx: &egui::Context,
        list: &[Batch],
        simulate: bool,
        ordered: bool,
    ) -> Result<()> {
        let plan = self.prepare(list, simulate, ordered)?;
        if !simulate {
            self.status_key.clear();
            self.status_text.clear();
        }
        if !simulate {
            let mut details = String::from(if ordered {
                "Confira o material e a ordem das folhas. O programa simula tudo e depois começa. Antes de cada folha nova, ele pergunta se você já a carregou.\n"
            } else {
                "Confira se o material está carregado e a lâmina, travada. O programa simula o corte e depois a máquina começa.\n"
            });
            for (_, label, payload) in &plan {
                details.push_str(&format!("\n{label}\n"));
                for (index, op) in payload.stages.iter().enumerate() {
                    if index > 0 && op.stage.pause_before {
                        details.push_str("Pausa para trocar a ferramenta\n");
                    }
                    details.push_str(&format!(
                        "{} • {}\n",
                        crate::ui::count(op.paths.len(), "linha", "linhas"),
                        op.stage.describe()
                    ));
                }
            }
            if rfd::MessageDialog::new()
                .set_title("Começar o corte?")
                .set_description(details)
                .set_buttons(rfd::MessageButtons::YesNo)
                .show()
                != rfd::MessageDialogResult::Yes
            {
                return Ok(());
            }
        }
        queue_lanes::start(self, ctx, plan, simulate);
        Ok(())
    }
    /// Resultados que chegaram desde o último quadro.
    pub fn poll(&mut self, ctx: &egui::Context) -> Vec<Outcome> {
        let mut results = vec![];
        for i in (0..self.runs.len()).rev() {
            if self.runs[i].task.is_finished() {
                let run = self.runs.remove(i);
                let result = run.task.join().unwrap_or_else(|_| {
                    Err(anyhow::anyhow!(
                        "O envio parou no meio. Veja a folha antes de enviar de novo."
                    ))
                });
                let failed = result.is_err();
                let job = run.label.clone();
                let line = self.history.record(run.device, run.label, result);
                let text = line.strip_prefix(&format!("{job} • ")).unwrap_or(&line);
                let outcome = Outcome {
                    failed,
                    text: text.to_owned(),
                    job,
                };
                self.outcome = Some(outcome.clone());
                results.push(outcome);
            }
        }
        if self.busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(400))
        }
        results
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Finishing {
    pub(crate) holder: u8,
    overcut: Pt,
    track: bool,
    feed: bool,
    feed_margin: f64,
}
impl Default for Finishing {
    fn default() -> Self {
        Self {
            holder: 1,
            overcut: [0.1; 2],
            track: false,
            feed: false,
            feed_margin: 0.,
        }
    }
}
#[derive(Serialize)]
pub struct Job {
    link: String,
    address: String,
    model: String,
    mat: String,
    #[serde(flatten)]
    finishing: Finishing,
    size: Pt,
    marks: bool,
    registration: [Pt; 2],
    /// Pede a busca de quatro marcas (TB124) em vez de três (TB123).
    quad: bool,
    stages: Vec<Operation>,
}
#[derive(Serialize)]
struct Operation {
    #[serde(flatten)]
    stage: Stage,
    paths: Vec<Path>,
}
impl Operation {
    // Geometry only. Machine homing, tool changes and final feed are excluded.
    fn distances_mm(&self) -> (f64, f64) {
        let passes = f64::from(self.stage.passes);
        let mut work = 0.;
        let mut idle = 0.;
        let mut previous = None;
        for path in &self.paths {
            let (Some(&start), Some(&end)) = (path.first(), path.last()) else {
                continue;
            };
            if let Some(last) = previous {
                idle += distance(last, start);
            }
            work += passes * path.windows(2).map(|w| distance(w[0], w[1])).sum::<f64>();
            idle += (passes - 1.) * distance(end, start);
            previous = Some(end);
        }
        (work, idle)
    }

    fn report(&self, number: usize) -> String {
        let (work, idle) = self.distances_mm();
        format!(
            "Etapa {number} ({}×): {work:.0} mm de corte e {idle:.0} mm de deslocamento",
            self.stage.passes
        )
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Stage {
    #[serde(default)]
    disabled: bool,
    #[serde(default)]
    pause_before: bool,
    action: Action,
    color: Option<Color>,
    by_line: bool,
    layer: Option<u32>,
    holder: u8,
    auto: bool,
    #[serde(default)]
    knife: Knife,
    #[serde(default)]
    smart: Smart,
    corners: bool,
    overcut: Pt,
    blade: u8,
    #[serde(serialize_with = "crate::speed::save")]
    speed: f64,
    pressure: u8,
    passes: u8,
    /// A área de onde vieram os valores, só na memória.
    #[serde(skip)]
    area: Option<u32>,
    /// Etapa de origem, para juntar o que ela dividiu.
    #[serde(skip)]
    source: usize,
}
#[derive(Clone, Serialize, Deserialize)]
struct HolderProfile {
    blade: u8,
    pressure: u8,
    #[serde(serialize_with = "crate::speed::save")]
    speed: f64,
    passes: u8,
    auto: bool,
    corners: bool,
    overcut: Pt,
}
impl From<&Stage> for HolderProfile {
    fn from(s: &Stage) -> Self {
        Self {
            blade: s.blade,
            pressure: s.pressure,
            speed: s.speed,
            passes: s.passes,
            auto: s.auto,
            corners: s.corners,
            overcut: s.overcut,
        }
    }
}
impl HolderProfile {
    fn apply(&self, s: &mut Stage) {
        s.blade = self.blade;
        s.pressure = self.pressure;
        s.speed = self.speed;
        s.passes = self.passes;
        s.auto = self.auto && !s.knife.special();
        s.corners = self.corners;
        s.overcut = self.overcut;
    }
}
fn validate_profiles(profiles: &[Option<HolderProfile>; 2], base: &Stage) -> Result<()> {
    for (index, profile) in profiles.iter().enumerate() {
        if let Some(p) = profile {
            let mut stage = base.clone();
            stage.action = Action::Cut;
            stage.knife = Knife::Standard;
            stage.holder = index as u8 + 1;
            p.apply(&mut stage);
            ensure!(
                stage.valid_tool() && stage.valid_settings(),
                "Há um valor fora do limite nos ajustes do suporte {}. Confira em Todos os ajustes.",
                index + 1
            );
        }
    }
    Ok(())
}
// Keep the file schema independent from connection data, jobs and artwork.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CutPreset {
    version: u8,
    material: String,
    mat: String,
    current: Stage,
    track: bool,
    feed: bool,
    feed_margin: f64,
    inner_first: bool,
    #[serde(default)]
    optimize_travel: bool,
    #[serde(default)]
    deduplicate_cuts: bool,
    pub(crate) mirror_x: bool,
    stages: Vec<Stage>,
    #[serde(default)]
    holder_profiles: [Option<HolderProfile>; 2],
}
impl CutPreset {
    fn capture(doc: &Doc, setup: &Setup) -> Self {
        Self {
            version: 1,
            material: doc.material.clone(),
            mat: setup.mat.clone(),
            current: setup.current(doc),
            track: setup.finishing.track,
            feed: setup.finishing.feed,
            feed_margin: setup.finishing.feed_margin,
            inner_first: setup.inner_first,
            optimize_travel: setup.optimize_travel,
            deduplicate_cuts: setup.deduplicate_cuts,
            mirror_x: setup.mirror_x,
            stages: setup.stages.clone(),
            holder_profiles: setup.holder_profiles.clone(),
        }
    }
    fn validate(&self) -> Result<()> {
        validate_profiles(&self.holder_profiles, &self.current)?;
        ensure!(
            self.version == 1,
            "Esta predefinição foi feita em uma versão mais nova do programa."
        );
        ensure!(
            MATS.iter().any(|m| m.0 == self.mat) && (0. ..=100.).contains(&self.feed_margin),
            "Base ou avanço inválido"
        );
        ensure!(
            !self.current.disabled && !self.current.pause_before,
            "O ajuste atual não permite desativação ou pausa"
        );
        for stage in std::iter::once(&self.current).chain(&self.stages) {
            ensure!(
                stage.action != Action::Print && stage.valid_tool() && stage.valid_settings(),
                "Ajustes de corte inválidos na predefinição"
            );
        }
        Ok(())
    }
    fn save(&self, path: &std::path::Path) -> Result<()> {
        self.validate()?;
        write_atomic(path, &serde_json::to_vec(self)?)
    }
    fn load(path: &std::path::Path) -> Result<Self> {
        let preset: Self = serde_json::from_slice(&fs::read(path)?)?;
        preset.validate()?;
        Ok(preset)
    }
    fn apply(self, doc: &mut Doc, setup: &mut Setup) {
        let s = self.current;
        doc.material = self.material;
        doc.blade = s.blade;
        doc.speed = s.speed;
        doc.pressure = s.pressure;
        doc.passes = s.passes;
        setup.mat = self.mat;
        setup.auto_mat = false;
        setup.action = s.action;
        setup.auto = s.auto;
        setup.knife = s.knife;
        setup.smart = s.smart;
        setup.corners = s.corners;
        setup.layer = s.layer;
        setup.color = s.color;
        setup.by_line = s.by_line;
        setup.finishing = Finishing {
            holder: s.holder,
            overcut: s.overcut,
            track: self.track,
            feed: self.feed,
            feed_margin: self.feed_margin,
        };
        setup.inner_first = self.inner_first;
        setup.optimize_travel = self.optimize_travel;
        setup.deduplicate_cuts = self.deduplicate_cuts;
        setup.mirror_x = self.mirror_x;
        setup.stages = self.stages;
        setup.holder_profiles = self.holder_profiles;
    }
}
impl Stage {
    /// O que precisa estar no suporte. A profundidade só conta quando é regulada à mão.
    fn tool(&self) -> (Action, bool, Knife, u8) {
        let set = self.auto || self.knife == Knife::Rotary || self.action == Action::Draw;
        let blade = if set { 0 } else { self.blade };
        (self.action, self.auto, self.knife, blade)
    }
    fn valid_tool(&self) -> bool {
        (1..=2).contains(&self.holder)
            && (!self.auto || (self.holder == 1 && self.action == Action::Cut))
            && (!self.knife.special()
                || (self.action == Action::Cut
                    && !self.auto
                    && self.smart.valid()
                    && (self.knife != Knife::Rotary || self.holder == 2)))
            && self.overcut.iter().all(|v| (0. ..=2.).contains(v))
    }
    fn valid_settings(&self) -> bool {
        crate::speed::valid(self.speed)
            && (1..=40).contains(&self.pressure)
            && self.blade <= 10
            && (1..=10).contains(&self.passes)
    }
    fn matches(&self, s: &Shape) -> bool {
        self.action == s.action
            && self.layer.is_none_or(|l| l == s.layer)
            && self
                .color
                .is_none_or(|c| c == filter_color(self.by_line, s))
    }
    fn describe(&self) -> String {
        let color = self
            .color
            .map(|[r, g, b]| {
                format!(
                    "{} #{r:02X}{g:02X}{b:02X}",
                    if self.by_line { "Linha" } else { "Fundo" }
                )
            })
            .unwrap_or("Todas as cores".into());
        let area = self
            .area
            .map(|n| format!("Área {n} • "))
            .unwrap_or_default();
        format!(
            "{area}{} • {} • {} • suporte {}{} • força {} • veloc. {} • lâmina {} • {}×",
            self.action.name(),
            color,
            self.layer
                .map(|l| format!("Camada {l}"))
                .unwrap_or("Todas as camadas".into()),
            self.holder,
            if self.auto {
                " AutoBlade".into()
            } else if self.knife.special() {
                format!(" {}", self.knife.name(self.holder))
            } else {
                String::new()
            },
            self.pressure,
            crate::speed::show(self.speed),
            self.blade,
            self.passes
        )
    }
}
fn filter_color(by_line: bool, s: &Shape) -> Color {
    if by_line && s.fill {
        s.appearance.edge.unwrap_or(s.color)
    } else {
        s.color
    }
}
fn inside_first(paths: &mut [(&Shape, &Path)]) -> Vec<usize> {
    use geo::{Contains, LineString, Polygon};
    if paths.len() < 2 {
        return vec![0; paths.len()];
    }
    let boxes: Vec<_> = paths
        .iter()
        .map(|(_, p)| {
            let mut b = Bounds {
                min: [f64::INFINITY; 2],
                max: [f64::NEG_INFINITY; 2],
            };
            for point in p.iter() {
                for (k, &v) in point.iter().enumerate() {
                    b.min[k] = b.min[k].min(v);
                    b.max[k] = b.max[k].max(v);
                }
            }
            b
        })
        .collect();
    // Sweep left to right. Test complete paths, since a concave outline
    // can contain both endpoints while excluding the middle of a segment.
    let mut order: Vec<_> = (0..paths.len()).collect();
    order.sort_by(|&i, &j| {
        boxes[i].min[0]
            .total_cmp(&boxes[j].min[0])
            .then_with(|| boxes[j].max[0].total_cmp(&boxes[i].max[0]))
            .then_with(|| boxes[i].min[1].total_cmp(&boxes[j].min[1]))
            .then_with(|| boxes[j].max[1].total_cmp(&boxes[i].max[1]))
    });
    let mut active: Vec<(usize, Polygon<f64>)> = vec![];
    let mut depths = vec![0usize; paths.len()];
    for i in order {
        let b = boxes[i];
        active.retain(|(j, _)| boxes[*j].max[0] >= b.min[0]);
        let mut line = None;
        for (j, poly) in &active {
            let outer = boxes[*j];
            if outer.contains(b.min)
                && outer.contains(b.max)
                && (outer.min != b.min || outer.max != b.max)
                && poly.contains(
                    line.get_or_insert_with(|| LineString::from(paths[i].1.clone()))
                        as &LineString<f64>,
                )
            {
                depths[i] += 1;
            }
        }
        if closed(paths[i].1) {
            active.push((
                i,
                Polygon::new(
                    line.unwrap_or_else(|| LineString::from(paths[i].1.clone())),
                    vec![],
                ),
            ));
        }
    }
    let mut result: Vec<_> = depths.into_iter().zip(paths.iter().copied()).collect();
    result.sort_by_key(|(depth, _)| std::cmp::Reverse(*depth));
    for (slot, &(_, item)) in paths.iter_mut().zip(&result) {
        *slot = item;
    }
    result.into_iter().map(|(depth, _)| depth).collect()
}

// Keep the first path and every cutting direction. Bound work for live previews.
fn optimize_travel(paths: &mut [(&Shape, &Path)], depths: &[usize]) {
    if paths.len() < 3 || paths.iter().any(|(_, p)| p.is_empty()) {
        return;
    }
    let gap = |a: &Path, b: &Path| distance(a[a.len() - 1], b[0]);
    let total =
        |items: &[(&Shape, &Path)]| items.windows(2).map(|w| gap(w[0].1, w[1].1)).sum::<f64>();
    let mut candidate = paths.to_vec();
    for i in 1..paths.len() {
        let prev = candidate[i - 1].1;
        let mut best = i;
        for j in i + 1..paths.len().min(i + 64) {
            if !depths.is_empty() && depths[j] != depths[i] {
                break;
            }
            if gap(prev, candidate[j].1) < gap(prev, candidate[best].1) {
                best = j;
            }
        }
        candidate.swap(i, best);
    }
    if total(&candidate) < total(paths) {
        paths.copy_from_slice(&candidate);
    }
}

#[test]
fn concave_cut_order() {
    let outline = vec![
        [0., 0.],
        [10., 0.],
        [10., 10.],
        [7., 10.],
        [7., 3.],
        [3., 3.],
        [3., 10.],
        [0., 10.],
        [0., 0.],
    ];
    let crossing = vec![[1., 8.], [9., 8.]];
    let inside = vec![[1., 2.], [9., 2.]];
    let shape = Shape::new("Teste", vec![outline, crossing, inside], INK);
    let mut paths: Vec<_> = shape.paths.iter().map(|p| (&shape, p)).collect();
    inside_first(&mut paths);
    assert_eq!(paths[0].1, &shape.paths[2]);
    assert_eq!(paths[1].1, &shape.paths[0]);
    assert_eq!(paths[2].1, &shape.paths[1]);
}

/// Se alguma parte da peça está na folha.
pub(crate) fn on_sheet(s: &Shape, size: Pt) -> bool {
    let b = s.bbox();
    (0..2).all(|k| {
        let (low, high) = (b.min[k], b.max[k]);
        // Uma linha reta em cima da borda também está na folha.
        low < size[k] && high > 0. || low == high && (0. ..=size[k]).contains(&low)
    })
}
fn source_groups<'a>(doc: &'a Doc, config: &Setup) -> Vec<(Stage, Vec<(&'a Shape, &'a Path)>)> {
    let mut all = output::cut_paths(doc);
    // Uma peça ao lado da folha espera a vez dela e não vai para a máquina.
    // A medida vale para a peça inteira, então é feita uma vez por peça e não por caminho.
    let mut seen = std::collections::HashMap::new();
    all.retain(|(s, _)| {
        *seen
            .entry(std::ptr::from_ref(*s))
            .or_insert_with(|| on_sheet(s, doc.size))
    });
    let stages = config.plan(doc);
    let profiles = config.holder_profiles.clone();
    let depth = autoblade(&config.model);
    let cricut = cricut(&config.model);
    let mut groups: Vec<_> = stages
        .into_iter()
        .enumerate()
        .flat_map(move |(source, mut stage)| {
            stage.source = source;
            let (primary, other): (Vec<_>, Vec<_>) = all
                .iter()
                .copied()
                .filter(|(s, _)| stage.matches(s))
                .partition(|(s, _)| {
                    s.send_holder == 0
                        || s.send_holder == stage.holder
                        || !(1..=2).contains(&stage.holder)
                });
            // Preserve empty stages for validation. Pause only once on a split stage.
            let mut groups = Vec::with_capacity(2);
            if !primary.is_empty() || other.is_empty() {
                groups.push((stage.clone(), primary));
            }
            if !other.is_empty() {
                let mut second = stage;
                second.holder = 3 - second.holder;
                second.auto = false;
                second.knife = Knife::Standard;
                second.pause_before &= groups.is_empty();
                groups.push((second, other));
            }
            groups
        })
        .collect();
    let areas = !config.areas.is_empty();
    if areas {
        groups = cut_areas::split(doc, config, groups);
    }
    for (stage, _) in &mut groups {
        if stage.area.is_none()
            && !cricut
            && stage.action == Action::Cut
            && (1..=2).contains(&stage.holder)
            && let Some(profile) = &profiles[usize::from(stage.holder - 1)]
        {
            profile.apply(stage);
        }
        stage.auto &= depth;
    }
    if areas {
        cut_areas::pause_for_tools(&mut groups);
    }
    groups
}
fn prepare_paths(config: &Setup, stage: &Stage, paths: &mut Vec<(&Shape, &Path)>) {
    if config.deduplicate_cuts && stage.action == Action::Cut && paths.len() > 1 {
        coincident_cuts::retain_unique(paths);
    }
    let depths = if config.inner_first && stage.action == Action::Cut {
        inside_first(paths)
    } else {
        Vec::new()
    };
    if config.optimize_travel {
        optimize_travel(paths, &depths);
    }
}
fn groups<'a>(
    doc: &'a Doc,
    config: &Setup,
) -> impl Iterator<Item = (Stage, Vec<(&'a Shape, &'a Path)>)> {
    source_groups(doc, config)
        .into_iter()
        .map(move |(stage, mut paths)| {
            prepare_paths(config, &stage, &mut paths);
            (stage, paths)
        })
}
pub fn travel_mm(doc: &Doc, config: &Setup) -> f64 {
    groups(doc, config)
        .map(|(stage, paths)| {
            paths
                .iter()
                .map(|(_, p)| p.windows(2).map(|e| distance(e[0], e[1])).sum::<f64>())
                .sum::<f64>()
                * stage.passes as f64
        })
        .sum()
}
pub fn selected_paths<'a>(doc: &'a Doc, config: &Setup) -> Vec<(&'a Shape, &'a Path)> {
    groups(doc, config).flat_map(|(_, paths)| paths).collect()
}
pub fn preview_passes<'a>(doc: &'a Doc, config: &Setup) -> Vec<(u8, &'a Shape, &'a Path)> {
    groups(doc, config)
        .flat_map(|(stage, paths)| {
            paths.into_iter().flat_map(move |(shape, path)| {
                (0..stage.passes).map(move |_| (stage.holder, shape, path))
            })
        })
        .collect()
}

/// Percurso com laços e ganchos, quando a lâmina da etapa precisa deles.
fn smart_route(
    doc: &Doc,
    config: &Setup,
    stage: &Stage,
    paths: &[(&Shape, &Path)],
) -> Option<crate::smart_cut::Route> {
    if !(stage.knife.special() && stage.smart.on) || stage.action != Action::Cut {
        return None;
    }
    // As marcas e a área de corte valem no lado da máquina, então o espelho entra aqui.
    let flip = |b: Bounds| {
        Bounds::between(
            config.output_point(b.min, doc.size[0]),
            config.output_point(b.max, doc.size[0]),
        )
    };
    let (frame, zones) = if doc.marks {
        (doc.registration_bounds(), doc.registration_zones())
    } else {
        (Bounds::between([0.; 2], doc.size), vec![])
    };
    let cuts: Vec<_> = paths.iter().map(|(_, p)| *p).collect();
    Some(crate::smart_cut::route(
        &cuts,
        output::cut_paths(doc).into_iter().map(|(_, p)| p),
        flip(frame),
        zones.into_iter().map(flip).collect(),
        stage.smart,
    ))
}
/// Traços acrescentados e quantos cantos ficaram sem espaço.
pub fn smart_extras(doc: &Doc, config: &Setup) -> (Vec<Path>, usize) {
    if config.stages.iter().all(|s| !s.knife.special())
        && !config.knife.special()
        && config.areas.iter().all(|a| !a.knife.special())
    {
        return Default::default();
    }
    let mut out = (vec![], 0);
    for (stage, paths) in groups(doc, config) {
        if let Some(route) = smart_route(doc, config, &stage, &paths) {
            out.0.extend(route.extra);
            out.1 += route.tight;
        }
    }
    out
}
/// Menor base da família do modelo em que a mídia cabe, ou a maior dela.
pub fn auto_mat(model: &str, size: Pt) -> &'static str {
    let family: &[&'static str] = match model {
        "Cameo4_Plus" | "Cameo5_Plus" | "Cameo5_Alpha_Plus" => {
            &["cameo_12x12", "cameo_12x24", "cameo_plus_15x15"]
        }
        "Cameo4_Pro" | "Cameo_Pro_MK-II" => &["cameo_12x12", "cameo_12x24", "cameo_pro_24x24"],
        "Portrait4" => &["portrait_8x12", "portrait_8_5x12"],
        "Cricut_Joy" => &["joy_4_5x6_5", "joy_4_5x12"],
        "Cricut_Joy_Xtra" => &["joy_xtra_8_5x12"],
        m if cricut(m) => &["cricut_12x12", "cricut_12x24"],
        m if m.starts_with("Portrait") => &["portrait_8x12"],
        _ => &["cameo_12x12", "cameo_12x24"],
    };
    family
        .iter()
        .find(|mat| {
            let [w, h] = crate::canvas::mat_size(mat, size);
            size[0] <= w + 0.01 && size[1] <= h + 0.01
        })
        .unwrap_or(&family[family.len() - 1])
}

// Visual estimate only: one speed unit represents 10 mm/s during a cutting pass.
pub fn preview_seconds(doc: &Doc, config: &Setup) -> f64 {
    groups(doc, config)
        .map(|(stage, paths)| {
            let length: f64 = paths
                .into_iter()
                .flat_map(|(_, path)| path.windows(2))
                .map(|pair| distance(pair[0], pair[1]))
                .sum();
            length * f64::from(stage.passes) / (10. * stage.speed.max(crate::speed::MIN))
        })
        .sum()
}

#[test]
fn preview_repeats_each_path_before_advancing() {
    let mut doc = Doc::default();
    for x in [0., 30.] {
        doc.shapes.push(Shape::new(
            "Linha",
            vec![vec![[x, 0.], [x + 20., 0.]]],
            TEAL,
        ));
    }
    let mut setup = Setup::default();
    let mut stage = setup.current(&doc);
    stage.passes = 2;
    stage.speed = 4.;
    setup.stages = vec![stage];
    let passes = preview_passes(&doc, &setup);
    assert_eq!(passes.len(), 4);
    assert!(std::ptr::eq(passes[0].2, passes[1].2));
    assert!(std::ptr::eq(passes[2].2, passes[3].2));
    assert!(!std::ptr::eq(passes[1].2, passes[2].2));
    assert_eq!(preview_seconds(&doc, &setup), 2.);
    setup.stages[0].speed = 2.;
    assert_eq!(preview_seconds(&doc, &setup), 4.);
    setup.stages[0].disabled = true;
    assert_eq!(preview_seconds(&doc, &setup), 0.);
    assert!(preview_passes(&doc, &setup).is_empty());
}

enum GroupBy {
    Color,
    Layer,
    LayerColor,
}
impl Setup {
    /// Sem etapas, áreas, filtros nem espelhamento: só os ajustes da ficha.
    pub(crate) fn plain(&mut self) {
        self.stages.clear();
        self.areas.clear();
        self.mirror_x = false;
        self.action = Action::Cut;
        self.layer = None;
        self.color = None;
    }
    /// Leva as etapas e os perfis para os limites do modelo escolhido.
    pub(crate) fn fit_model(&mut self) {
        let (force, speed) = (force_max(&self.model), speed_max(&self.model));
        for s in &mut self.stages {
            s.pressure = s.pressure.min(force);
            s.speed = s.speed.min(speed);
        }
        for p in self.holder_profiles.iter_mut().flatten() {
            p.pressure = p.pressure.min(force);
            p.speed = p.speed.min(speed);
        }
        self.fit_areas();
    }
    pub(crate) fn has_cut_overrides(&self) -> bool {
        !self.stages.is_empty() || self.holder_profiles.iter().any(Option::is_some)
    }
    pub fn output_point(&self, [x, y]: Pt, width: f64) -> Pt {
        [if self.mirror_x { width - x } else { x }, y]
    }
    fn machine_key(&self) -> String {
        format!("{}:{}", self.link, self.address.trim().to_uppercase())
    }
    fn plan(&self, doc: &Doc) -> Vec<Stage> {
        if cricut(&self.model) {
            // O arquivo leva vinco, caneta e corte de uma vez, uma vez cada.
            let has = |a: &Action| doc.visible().any(|s| s.action == *a);
            let stage = |action| Stage {
                action,
                layer: None,
                color: None,
                auto: false,
                knife: Knife::Standard,
                passes: 1,
                ..self.current(doc)
            };
            [Action::Draw, Action::Score, Action::Cut]
                .into_iter()
                .filter(has)
                .map(stage)
                .collect()
        } else if self.stages.is_empty() {
            vec![self.current(doc)]
        } else {
            self.stages
                .iter()
                .filter(|stage| !stage.disabled)
                .cloned()
                .collect()
        }
    }
    fn split_current(&mut self, doc: &Doc, group: GroupBy) {
        let current = self.current(doc);
        let mut seen = std::collections::BTreeSet::new();
        for (shape, _) in output::cut_paths(doc) {
            if !current.matches(shape) {
                continue;
            }
            let mut stage = current.clone();
            if matches!(group, GroupBy::Layer | GroupBy::LayerColor) {
                stage.layer = Some(shape.layer)
            }
            if matches!(group, GroupBy::Color | GroupBy::LayerColor) {
                stage.color = Some(filter_color(stage.by_line, shape))
            }
            if seen.insert((stage.layer, stage.color))
                && !self.stages.iter().any(|s| {
                    s.action == stage.action
                        && s.layer == stage.layer
                        && s.color == stage.color
                        && (s.color.is_none() || s.by_line == stage.by_line)
                })
            {
                self.stages.push(stage);
            }
        }
    }
    fn current(&self, doc: &Doc) -> Stage {
        Stage {
            disabled: false,
            pause_before: false,
            action: self.action,
            color: self.color,
            by_line: self.by_line,
            layer: self.layer,
            holder: self.finishing.holder,
            auto: self.auto
                && self.action == Action::Cut
                && self.finishing.holder == 1
                && !self.knife.special()
                && autoblade(&self.model),
            knife: if self.action == Action::Cut {
                self.knife
            } else {
                Knife::Standard
            },
            smart: self.smart,
            corners: self.corners,
            overcut: self.finishing.overcut,
            blade: doc.blade,
            speed: doc.speed,
            pressure: doc.pressure,
            passes: doc.passes,
            area: None,
            source: 0,
        }
    }
    pub fn filters(&mut self, ui: &mut egui::Ui, doc: &Doc) {
        let options = [Action::Cut, Action::Draw, Action::Score].map(|a| (a, a.name()));
        choice(ui, &mut self.action, &options);
        title(ui, "Filtrar as cores por");
        let kinds = [(false, "Preenchimento"), (true, "Linha")];
        if choice(ui, &mut self.by_line, &kinds) {
            self.color = None;
        }
        let layers: std::collections::BTreeSet<u32> = doc
            .visible()
            .filter(|s| s.action == self.action)
            .map(|s| s.layer)
            .collect();
        let colors: std::collections::BTreeSet<Color> = doc
            .visible()
            .filter(|s| s.action == self.action)
            .map(|s| filter_color(self.by_line, s))
            .collect();
        let layer_label = |id| match doc
            .layer_names
            .get(&id)
            .filter(|name| !name.trim().is_empty())
        {
            Some(name) => format!("{id} • {name}"),
            None => format!("Camada {id}"),
        };
        let hex = |[r, g, b]: Color| format!("#{r:02X}{g:02X}{b:02X}");
        let shown = self
            .layer
            .map_or_else(|| "Todas as camadas".into(), layer_label);
        dropdown(ui, "Camada", &shown, |ui| {
            ui.selectable_value(&mut self.layer, None, "Todas as camadas");
            for layer in layers {
                ui.selectable_value(&mut self.layer, Some(layer), layer_label(layer));
            }
        });
        let shown = self.color.map_or_else(|| "Todas as cores".into(), hex);
        dropdown(ui, "Cor", &shown, |ui| {
            ui.selectable_value(&mut self.color, None, "Todas as cores");
            for color in colors {
                ui.horizontal(|ui| {
                    crate::ui::dot(ui, color);
                    ui.selectable_value(&mut self.color, Some(color), hex(color));
                });
            }
        });
        let some = self.color.is_some() || self.layer.is_some();
        if bar(ui, "Limpar filtros", some).clicked() {
            self.color = None;
            self.layer = None
        }
    }
}
pub fn job(doc: &Doc, config: &Setup, simulate: bool) -> Result<Job> {
    ensure!(
        !cricut(&config.model),
        "A {} recebe o trabalho pelo Design Space. Use Salvar para o Design Space, no pé do Enviar.",
        model_name(&config.model)
    );
    doc.validate()?;
    validate_profiles(&config.holder_profiles, &config.current(doc))?;
    cut_areas::validate(doc, config)?;
    if doc.marks {
        ensure!(
            doc.registration_valid(),
            "As marcas de registro não cabem na folha. Ajuste em Marcas e impressão."
        );
        ensure!(
            !doc.registration_settings.four || four_marks(&config.model),
            "A {} lê três marcas de registro, e a página tem quatro. Ajuste em Marcas e impressão e imprima a folha de novo.",
            model_name(&config.model)
        );
        // Graphtec.py emits TB51,400 and TB53,10 in 20 units/mm.
        let r = doc.registration_settings;
        ensure!(
            r.length == 20. && r.width == 0.5,
            "A máquina procura marcas de 20 mm por 0,5 mm, e as desta página são outras. Ajuste em Marcas e impressão e imprima a folha de novo."
        );
    }
    ensure!(
        MODELS.contains(&config.model.as_str()) && MATS.iter().any(|m| m.0 == config.mat),
        "Escolha o modelo da máquina e a base antes de enviar."
    );
    ensure!(
        config.action != Action::Print,
        "Imprimir não usa a máquina. Escolha Cortar, Desenhar ou Vincar."
    );
    let link = if simulate {
        "Sim"
    } else {
        config.link.as_str()
    };
    if !simulate {
        ensure!(
            matches!(link, "USB" | "BLE" | "RFCOMM") && !config.address.trim().is_empty(),
            "Nenhuma máquina conectada. Abra Conexão, escolha a máquina e clique em Conectar."
        )
    }
    ensure!(
        (0. ..=100.).contains(&config.finishing.feed_margin),
        "A margem depois do corte vai de 0 a 100 mm."
    );
    ensure!(
        config.stages.is_empty() || config.stages.iter().any(|s| !s.disabled),
        "Todas as etapas estão desligadas. Ligue ao menos uma em Todos os ajustes."
    );
    let mut stages = Vec::new();
    let mut tools = [None; 2];
    let mut seen = std::collections::HashSet::new();
    let mut unseen = |i: usize, paths: &[(&Shape, &Path)]| {
        ensure!(
            paths
                .iter()
                .all(|(_, p)| seen.insert(std::ptr::from_ref(*p))),
            "A etapa {} repete linhas que já estão em outra. Mude os filtros. Para cortar duas vezes, aumente as Passadas.",
            i + 1
        );
        Ok(())
    };
    let areas = !config.areas.is_empty();
    if areas {
        // As áreas tiram as linhas repetidas antes. O conflito entre etapas se vê sem elas.
        let whole = source_groups(doc, &config.general());
        for (i, (_, paths)) in whole.iter().enumerate() {
            unseen(i, paths)?;
        }
    }
    for (i, (stage, mut selected)) in source_groups(doc, config).into_iter().enumerate() {
        let who = stage
            .area
            .map_or_else(|| format!("etapa {}", i + 1), |n| format!("Área {n}"));
        ensure!(
            !selected.is_empty(),
            "A etapa {} não tem nada para cortar. Marque as peças com Todas ou Só a borda e confira os filtros de cor e camada.",
            i + 1
        );
        ensure!(
            stage.valid_tool(),
            "A ferramenta da {who} não funciona nesse suporte. Troque o suporte ou a lâmina."
        );
        ensure!(
            stage.knife.fits(&config.model, stage.holder),
            "{} não serve no suporte {} da {}",
            stage.knife.name(stage.holder),
            stage.holder,
            model_name(&config.model)
        );
        if i > 0 && stage.pause_before {
            ensure!(
                !areas || !config.finishing.feed,
                "O corte para no meio, para trocar ou regular a lâmina. Desligue Avançar material após corte ou use a mesma lâmina nas áreas."
            );
            ensure!(
                !config.finishing.feed,
                "Desligue Avançar material após corte para usar pausas entre etapas."
            );
            tools = [None; 2];
        }
        let tool = &mut tools[usize::from(stage.holder - 1)];
        let required = stage.tool();
        ensure!(
            tool.is_none_or(|t| t == required),
            "O suporte {} precisa de duas ferramentas ou profundidades no mesmo trabalho. Ligue a pausa antes da etapa em que a troca acontece.",
            stage.holder
        );
        *tool = Some(required);
        if !areas {
            unseen(i, &selected)?;
        }
        // Validate overlapping filters on every source path before dropping duplicates.
        prepare_paths(config, &stage, &mut selected);
        let mut stage = stage;
        let turned = smart_route(doc, config, &stage, &selected);
        let paths: Vec<Path> = match &turned {
            // Cada passada refaz os laços e ganchos, então a repetição já vai no percurso.
            Some(route) => {
                let passes = usize::from(std::mem::replace(&mut stage.passes, 1));
                stage.corners = false;
                route
                    .paths
                    .iter()
                    .flat_map(|made| std::iter::repeat_n(made, passes).flatten())
                    .cloned()
                    .collect()
            }
            None => selected.iter().map(|(_, p)| (*p).clone()).collect(),
        };
        let paths: Vec<Path> = paths
            .into_iter()
            .map(|p| {
                p.into_iter()
                    .map(|point| config.output_point(point, doc.size[0]))
                    .collect()
            })
            .collect();
        let frame = if doc.marks {
            doc.registration_bounds()
        } else {
            Bounds {
                min: [0.; 2],
                max: doc.size,
            }
        };
        ensure!(
            paths.iter().flatten().all(|&p| frame.contains(p)),
            "Há linhas de corte fora da folha ou da área entre as marcas. Traga as peças para dentro ou aumente a folha."
        );
        if doc.marks {
            let [w, h] = frame.size();
            let zones = doc.registration_zones();
            ensure!(
                w > 40. && h > 40.,
                "A folha é pequena demais para as marcas de registro."
            );
            for path in &paths {
                for line in path.windows(2) {
                    let b = Bounds::between(line[0], line[1]);
                    ensure!(
                        zones.iter().all(|zone| (0..2).any(
                            |axis| b.max[axis] < zone.min[axis] || b.min[axis] > zone.max[axis]
                        )),
                        "Uma linha de corte passa por cima das marcas de registro. Afaste as peças das áreas sombreadas nos cantos."
                    );
                }
            }
        }
        ensure!(
            stage.valid_settings(),
            "A {who} tem força, velocidade, lâmina ou passadas fora do limite."
        );
        let (force, speed) = (force_max(&config.model), speed_max(&config.model));
        ensure!(
            stage.pressure <= force && stage.speed <= speed,
            "A {} vai até força {force} e velocidade {speed}. Confira a {who}.",
            model_name(&config.model)
        );
        stages.push(Operation { stage, paths });
    }
    Ok(Job {
        link: link.into(),
        address: config.address.trim().into(),
        model: format!("Silhouette_{}", config.model),
        mat: config.mat.clone(),
        stages,
        finishing: config.finishing.clone(),
        size: doc.size,
        marks: doc.marks,
        quad: doc.marks && doc.registration_settings.four,
        registration: [
            doc.registration_bounds().min,
            doc.registration_bounds().size(),
        ],
    })
}
/// O componente que fala com a máquina está nesta cópia do programa.
pub(crate) fn driver_ready() -> bool {
    crate::components::root("plotter-libs/usb").is_some()
}
fn driver(request: &impl Serialize) -> Result<serde_json::Value> {
    let target = crate::components::root("plotter-libs/usb").context(
        "Esta cópia do Cisnel está sem a parte que fala com a máquina. Baixe o Cisnel.exe completo",
    )?;
    ensure!(
        target.join("plotter-libs/usb").exists(),
        "A comunicação com a máquina vem no Cisnel.exe completo"
    );
    let bytes = serde_json::to_vec(request)?;
    let mut cmd = crate::components::python()?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd
        .args([concat!(
            include_str!("usbprint.py"),
            "\n",
            include_str!("plotter.py")
        )
        .trim_start_matches('\u{feff}')])
        .arg(target)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("Python 3.13 indisponível")?;
    let written = child.stdin.take().unwrap().write_all(&bytes);
    let output = child.wait_with_output()?;
    ensure!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr).trim()
    );
    written?;
    serde_json::from_slice(&output.stdout).context("Driver sem confirmação")
}
pub fn run_job(payload: Job) -> Result<String> {
    ensure!(payload.link == "Sim", "Apenas simulação");
    simulate_parts(&mut payload.parts())
}
impl Job {
    // Same nesting as plotter.py: repeat each path before moving to the next.
    fn passes(&self) -> impl Iterator<Item = (usize, usize, u8, &Path)> {
        self.stages.iter().enumerate().flat_map(|(stage, op)| {
            op.paths.iter().enumerate().flat_map(move |(index, path)| {
                (1..=op.stage.passes).map(move |pass| (stage, index, pass, path))
            })
        })
    }

    fn preview(&self, ui: &mut egui::Ui, step: &mut usize) {
        let count = self.passes().count();
        if count == 0 {
            return;
        }
        ui.collapsing("Percurso por etapa", |ui| {
            for (i, operation) in self.stages.iter().enumerate() {
                ui.label(operation.report(i + 1));
            }
            note(ui, "Estimativa geométrica dentro de cada etapa. Inclui retornos entre passadas e deslocamentos entre caminhos.");
        });
        *step = (*step).clamp(1, count);
        ui.horizontal(|ui| {
            if ui.add_enabled(*step > 1, egui::Button::new("◀")).clicked() {
                *step -= 1;
            }
            ui.add(egui::Slider::new(step, 1..=count).show_value(false));
            if ui
                .add_enabled(*step < count, egui::Button::new("▶"))
                .clicked()
            {
                *step += 1;
            }
        });
        let (stage, index, pass, path) = self.passes().nth(*step - 1).unwrap();
        let current = &self.stages[stage].stage;
        ui.label(format!(
            "{step}/{count} • Etapa {} • {}",
            stage + 1,
            current.action.name()
        ));
        note(
            ui,
            &format!(
                "Caminho {} • Passada {pass}/{} • Suporte {}",
                index + 1,
                current.passes,
                current.holder
            ),
        );
        if stage > 0 && current.pause_before && index == 0 && pass == 1 {
            note(ui, "Pausa para troca antes desta etapa");
        }
        let (rect, _) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 172.), egui::Sense::hover());
        let paint = ui.painter_at(rect);
        let [w, h] = self.size;
        let scale = ((rect.width() - 12.).max(1.) as f64 / w).min(160. / h);
        let pos = |[x, y]: Pt| {
            rect.center() + egui::vec2(((x - w / 2.) * scale) as f32, ((y - h / 2.) * scale) as f32)
        };
        // Folha branca nos dois temas.
        let c = &theme::CLARO;
        paint.rect_filled(
            egui::Rect::from_two_pos(pos([0., 0.]), pos(self.size)),
            0.,
            c.painel,
        );
        let draw = |p: &Path, width: f32, tint| {
            paint.add(egui::Shape::line(
                p.iter().copied().map(pos).collect(),
                egui::Stroke::new(width, tint),
            ));
        };
        for (s, op) in self.stages.iter().enumerate() {
            for (i, p) in op.paths.iter().enumerate() {
                if (s, i) != (stage, index) {
                    draw(
                        p,
                        1.2,
                        if (s, i) < (stage, index) {
                            c.ok
                        } else {
                            c.borda_forte
                        },
                    );
                }
            }
        }
        draw(path, 2., c.suporte1);
        if let Some(&end) = path.last() {
            paint.circle_filled(pos(end), 3., c.tinta);
        }
        note(ui, "Verde • concluído   Laranja • atual   Cinza • próximo");
    }

    fn parts(mut self) -> Vec<Self> {
        let mut parts = Vec::new();
        for op in std::mem::take(&mut self.stages) {
            if op.stage.pause_before && !self.stages.is_empty() {
                parts.push(Self {
                    link: self.link.clone(),
                    address: self.address.clone(),
                    model: self.model.clone(),
                    mat: self.mat.clone(),
                    finishing: self.finishing.clone(),
                    size: self.size,
                    marks: self.marks,
                    registration: self.registration,
                    quad: self.quad,
                    stages: std::mem::take(&mut self.stages),
                });
            }
            self.stages.push(op);
        }
        parts.push(self);
        parts
    }
}
fn simulate_parts(parts: &mut [Job]) -> Result<String> {
    let mut reports = Vec::new();
    let mut number = 0;
    for part in parts {
        let mut report = simulate_job(part)?;
        for operation in &part.stages {
            number += 1;
            report.push_str(" • ");
            report.push_str(&operation.report(number));
        }
        reports.push(report);
    }
    Ok(reports.join(" • Pausa para trocar a ferramenta • "))
}
fn paths(answer: &serde_json::Value) -> usize {
    answer["paths"].as_u64().unwrap_or(0) as usize
}
fn simulate_job(payload: &mut Job) -> Result<String> {
    let real = std::mem::replace(&mut payload.link, "Sim".into());
    let preview = driver(payload);
    payload.link = real;
    let preview = preview?;
    ensure!(
        preview["bytes"].as_u64().unwrap_or(0) > 0,
        "O simulador não gerou comandos"
    );
    Ok(format!(
        "{}, {}",
        crate::ui::count(paths(&preview), "linha", "linhas"),
        crate::ui::count(
            preview["points"].as_u64().unwrap_or(0) as usize,
            "ponto",
            "pontos"
        )
    ))
}
fn send_job(payload: &Job) -> Result<String> {
    let actual = driver(payload)?;
    Ok(format!(
        "{} • {}",
        crate::ui::count(paths(&actual), "linha feita", "linhas feitas"),
        sent_tools(&actual)
    ))
}
/// O que foi para a máquina em cada etapa, para comparar com o corte.
fn sent_tools(answer: &serde_json::Value) -> String {
    let tools = answer["tools"].as_array().map_or(&[][..], Vec::as_slice);
    tools
        .iter()
        .map(|t| {
            let depth = if t["sent"] == true {
                format!("lâmina {} ajustada pela máquina", t["blade"])
            } else {
                "lâmina ajustada à mão".to_owned()
            };
            format!(
                "Suporte {}: força {}, velocidade {}, {depth}",
                t["holder"],
                t["force"],
                crate::speed::show(t["speed"].as_f64().unwrap_or_default())
            )
        })
        .collect::<Vec<_>>()
        .join(" • ")
}
fn scoped_document<'a>(doc: &'a Doc, selection: &[usize], only: bool) -> std::borrow::Cow<'a, Doc> {
    if !only {
        return std::borrow::Cow::Borrowed(doc);
    }
    // Preserve document order, ignoring duplicate and stale indices.
    let indices: std::collections::BTreeSet<_> = selection.iter().copied().collect();
    let shapes = indices
        .into_iter()
        .filter_map(|i| doc.shapes.get(i))
        .filter(|s| s.action != Action::Print)
        .cloned()
        .collect();
    std::borrow::Cow::Owned(Doc {
        unchecked: doc.unchecked,
        follow_dash: doc.follow_dash,
        art: None,
        art_dpi: None,
        group_names: Default::default(),
        boards: Default::default(),
        bleed: None,
        bleed_keep: doc.bleed_keep,
        shapes,
        registration_settings: doc.registration_settings,
        guides: doc.guides.clone(),
        layer_names: doc.layer_names.clone(),
        size: doc.size,
        marks: doc.marks,
        material: doc.material.clone(),
        pressure: doc.pressure,
        speed: doc.speed,
        passes: doc.passes,
        blade: doc.blade,
    })
}
impl App {
    pub fn cut_document(&self) -> std::borrow::Cow<'_, Doc> {
        self.cut_pieces(!self.live_areas().is_empty())
    }
    /// Com `apart`, cada borda unida é uma peça, e cada uma pode cair em uma área.
    fn cut_pieces(&self, apart: bool) -> std::borrow::Cow<'_, Doc> {
        let doc = scoped_document(&self.doc, &self.sel, self.fleet.selection_only);
        crate::send_actions::outlined_pieces(doc, apart)
    }

    pub(crate) fn batch(&self) -> Batch {
        Batch {
            name: self
                .settings
                .machines
                .get(&self.fleet.setup.machine_key())
                .filter(|name| !name.trim().is_empty())
                .cloned()
                .unwrap_or_else(|| self.station.clone()),
            doc: {
                // A fila leva só esta prancheta, e a arte não é cortada.
                let page = self.cut_document();
                page.board_doc(page.board()).settled().into_owned()
            },
            setup: self.send_setup().into_owned(),
        }
    }
    pub fn send_options(&mut self, ui: &mut egui::Ui) {
        if ui
            .check(&mut self.fleet.selection_only, "Cortar somente a seleção")
            .changed()
        {
            self.fleet.preview_step = 0;
        }
        if self.fleet.selection_only {
            note(
                ui,
                &format!(
                    "{} selecionados • Os filtros das etapas continuam ativos. A fila guarda a seleção atual.",
                    self.sel.len()
                ),
            );
        }
    }
    pub fn plotter_panel(&mut self, ui: &mut egui::Ui) {
        ui.collapsing("Predefinições de corte", |ui| {
            note(ui, "Abrir substitui a ficha, a base, os filtros e as etapas. Mantém a arte, o modelo e a conexão.");
            ui.horizontal(|ui| {
                let size = share(ui, 2, 30.);
                if push(ui, "Salvar ajustes…", true, size).clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .add_filter("Predefinição de corte", &["srcut"])
                        .set_file_name("corte.srcut").save_file() {
                    self.run(|app| {
                        CutPreset::capture(&app.doc, &app.fleet.setup).save(&path)?;
                        app.message = "Predefinição de corte salva".into();
                        Ok(())
                    });
                }
                if push(ui, "Abrir ajustes…", true, size).clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .add_filter("Predefinição de corte", &["srcut"]).pick_file() {
                    self.run(|app| {
                        let preset = CutPreset::load(&path)?;
                        app.checkpoint();
                        preset.apply(&mut app.doc, &mut app.fleet.setup);
                        app.fleet.preview_step = 0;
                        app.message = "Predefinição aplicada. Confira as camadas, os filtros e o espelhamento antes de enviar.".into();
                        Ok(())
                    });
                }
            });
        });
        ui.check(
            &mut self.fleet.setup.mirror_x,
            "Espelhar saída horizontalmente",
        );
        if self.fleet.setup.mirror_x {
            note(
                ui,
                "Transfer • todas as etapas serão espelhadas no centro da folha. A arte original permanece intacta.",
            );
            if self.doc.marks {
                note(
                    ui,
                    "As marcas permanecem fixas. Confira se a impressão já está espelhada.",
                );
            }
        }
        ui.collapsing("Simular por passada", |ui| {
            match job(&self.cut_document(), &self.send_setup(), true) {
                Ok(plan) => plan.preview(ui, &mut self.fleet.preview_step),
                Err(error) => note(ui, &error.to_string()),
            }
        });
        heading(ui, "Máquina");
        let cfg = &mut self.fleet.setup;
        let mut link = cfg.link.clone();
        let mut at = LINKS.iter().position(|l| l.0 == link).unwrap_or(0);
        let options = [0, 1, 2, 3].map(|i| (i, LINKS[i].1));
        if choice(ui, &mut at, &options) {
            link = LINKS[at].0.into();
            self.fleet.devices.clear();
            self.fleet.diagnostic.clear();
            cfg.link = link;
            cfg.address.clear()
        }
        if self
            .fleet
            .scan
            .as_ref()
            .is_some_and(|(_, task)| task.is_finished())
        {
            let (link, task) = self.fleet.scan.take().unwrap();
            let result = task
                .join()
                .unwrap_or_else(|_| Err(anyhow::anyhow!("Busca interrompida")));
            if link == cfg.link {
                self.fleet.diagnostic = match result {
                    Ok(devices) => {
                        self.fleet.devices = devices;
                        match self.fleet.devices.len(){
                            0 if link=="BLE"=>"Nenhuma máquina encontrada por Bluetooth. Confira se ela está ligada e por perto.".into(),
                            0=>"Nenhuma máquina encontrada no USB. Ligue a máquina, confira o cabo e procure de novo.".into(),
                            n=>format!("{} por {link}. A busca não confere o material nem se a máquina está pronta.", crate::ui::count(n, "máquina encontrada", "máquinas encontradas"))
                        }
                    }
                    Err(e) => format!(
                        "A busca por {link} não deu certo. {}",
                        crate::plain::explain(&e)
                    ),
                }
            }
        }
        if let Some((link, _)) = &self.fleet.scan {
            ui.spinner();
            note(ui, &format!("Procurando máquinas por {link}…"));
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(200));
        }
        if matches!(cfg.link.as_str(), "USB" | "BLE") {
            let free = self.fleet.scan.is_none() && self.fleet.status_task.is_none();
            if bar(ui, &format!("Procurar por {}", cfg.link), free).clicked() {
                let link = cfg.link.clone();
                self.fleet.devices.clear();
                self.fleet.diagnostic.clear();
                cfg.address.clear();
                self.fleet.scan = Some((
                    link.clone(),
                    std::thread::spawn(move || {
                        Ok(serde_json::from_value(driver(
                            &serde_json::json!({"scan":link}),
                        )?)?)
                    }),
                ));
            }
            if !self.fleet.diagnostic.is_empty() {
                note(ui, &self.fleet.diagnostic);
            }
            for (address, name) in &self.fleet.devices {
                if ui
                    .selectable_label(
                        cfg.address == *address,
                        format!(
                            "{} • {address}",
                            model_name(name.trim_start_matches("Silhouette_"))
                        ),
                    )
                    .clicked()
                {
                    cfg.address = address.clone();
                    cfg.model = name.trim_start_matches("Silhouette_").into();
                    self.settings.last_machine = Some(cfg.model.clone());
                    self.settings.fixed_machine = false;
                }
            }
        }
        if matches!(cfg.link.as_str(), "BLE" | "RFCOMM") {
            ui.add(
                egui::TextEdit::singleline(&mut cfg.address)
                    .desired_width(f32::INFINITY)
                    .hint_text("Endereço Bluetooth da máquina"),
            );
        }
        if cfg.link != "Sim" && !cfg.address.trim().is_empty() {
            let key = cfg.machine_key();
            let mut alias = self
                .settings
                .machines
                .get(&key)
                .cloned()
                .unwrap_or_default();
            if ui
                .add(
                    egui::TextEdit::singleline(&mut alias)
                        .desired_width(f32::INFINITY)
                        .hint_text("Nome que você dá à máquina"),
                )
                .changed()
            {
                if alias.trim().is_empty() {
                    self.settings.machines.remove(&key);
                } else {
                    self.settings.machines.insert(key, alias);
                }
            }
        }
        device_status::panel(ui, &mut self.fleet);
        let cfg = &mut self.fleet.setup;
        dropdown(ui, "Modelo", &model_name(&cfg.model), |ui| {
            for &model in MODELS {
                brand_line(ui, model);
                ui.selectable_value(&mut cfg.model, model.into(), model_name(model));
            }
        });
        let mat = MATS
            .iter()
            .find(|m| m.0 == cfg.mat)
            .map_or("Selecionar", |m| m.1);
        dropdown(ui, "Base", mat, |ui| {
            for &(key, label) in MATS.iter().filter(|m| mat_serves(&cfg.model, m.0)) {
                if ui
                    .selectable_value(&mut cfg.mat, key.into(), label)
                    .clicked()
                {
                    cfg.auto_mat = false;
                }
            }
        });
        if cfg.action == Action::Cut
            && ui
                .check(&mut cfg.auto, "Lâmina automática (AutoBlade)")
                .changed()
            && cfg.auto
        {
            cfg.knife = Knife::Standard;
        }
        ui.check(&mut cfg.corners, "Levantar nos cantos");
        holder_profile::editor(ui, cfg, &self.doc);
        ui.collapsing("Ferramenta e avanço", |ui| {
            let f = &mut cfg.finishing;
            if choice(ui, &mut f.holder, &[(1, "Suporte 1"), (2, "Suporte 2")]) {
                cfg.knife = Knife::Standard;
                cfg.auto = f.holder == 1;
            }
            if cfg.corners {
                crate::ui::num(ui, "Início (mm)", &mut f.overcut[0], 0., 2.);
                crate::ui::num(ui, "Fim (mm)", &mut f.overcut[1], 0., 2.);
            }
            ui.check(&mut f.track, "Reforçar tração");
            ui.check(&mut f.feed, "Avançar material após corte");
            if f.feed {
                crate::ui::num(ui, "Margem (mm)", &mut f.feed_margin, 0., 100.);
            }
        });
        if cfg.action == Action::Score {
            note(ui, "Use a ferramenta de vinco e ajuste a força na ficha.")
        }
        if ui.check(&mut cfg.deduplicate_cuts, "Evitar cortes coincidentes")
            .on_hover_text("Mantém o primeiro caminho com os mesmos vértices, inclusive em sentido inverso ou com outro início no contorno fechado. Aplica-se por etapa e suporte. Preserva as passadas, o desenho e o vinco.")
            .changed()
        {
            self.fleet.preview_step = 0;
        }
        ui.check(&mut cfg.inner_first, "Priorizar cortes internos")
            .on_hover_text("Em cada etapa de corte, prioriza caminhos contidos em contornos fechados, mesmo entre camadas. Mantém a ordem das etapas.");
        ui.check(&mut cfg.optimize_travel, "Reduzir deslocamentos entre caminhos")
            .on_hover_text("Muda a ordem das linhas para a lâmina andar menos entre uma e outra. Os cortes de dentro continuam primeiro.");
        heading(ui, "Etapas da folha");
        note(
            ui,
            "Adicione a ação, os filtros, o suporte e a ficha atuais. Com etapas, só a lista será enviada, na ordem indicada.",
        );
        if bar(ui, "Adicionar etapa atual", true).clicked() {
            cfg.stages.push(cfg.current(&self.doc));
        }
        let mut remove = None;
        title(ui, "Separar a ação e os filtros atuais em etapas");
        ui.horizontal(|ui| {
            let size = share(ui, 2, 30.);
            if push(
                ui,
                if cfg.by_line {
                    "Por cor de linha"
                } else {
                    "Por preenchimento"
                },
                true,
                size,
            )
            .clicked()
            {
                cfg.split_current(
                    &scoped_document(&self.doc, &self.sel, self.fleet.selection_only),
                    GroupBy::Color,
                );
            }
            if push(ui, "Por camada", true, size).clicked() {
                cfg.split_current(
                    &scoped_document(&self.doc, &self.sel, self.fleet.selection_only),
                    GroupBy::Layer,
                );
            }
        });
        if push(
            ui,
            if cfg.by_line {
                "Camada e cor de linha"
            } else {
                "Camada e preenchimento"
            },
            true,
            egui::vec2(ui.available_width(), 30.),
        )
        .clicked()
        {
            cfg.split_current(
                &scoped_document(&self.doc, &self.sel, self.fleet.selection_only),
                GroupBy::LayerColor,
            );
        }
        let mut up = None;
        let (force, speed) = (force_max(&cfg.model), speed_max(&cfg.model));
        for (i, stage) in cfg.stages.iter_mut().enumerate() {
            ui.push_id(("stage", i), |ui| {
                let mut active = !stage.disabled;
                ui.horizontal(|ui| {
                    if ui.check(&mut active, format!("Etapa {}", i + 1)).changed() {
                        stage.disabled = !active;
                    }
                    if let Some(c) = stage.color {
                        crate::ui::dot(ui, c);
                    }
                });
                if i > 0 {
                    ui.check(
                        &mut stage.pause_before,
                        "Pausar antes para troca de ferramenta ou material",
                    );
                }
                ui.label(stage.describe());
                ui.horizontal(|ui| {
                    if i > 0 && crate::shell::edit_sections::act(ui, "Subir").clicked() {
                        up = Some(i)
                    }
                    if crate::shell::edit_sections::act(ui, "Remover").clicked() {
                        remove = Some(i)
                    }
                });
                ui.collapsing("Ajustar etapa", |ui| {
                    let holders = [(1, "Suporte 1"), (2, "Suporte 2")];
                    if choice(ui, &mut stage.holder, &holders) {
                        stage.auto &= stage.holder == 1;
                    }
                    amount(ui, "Lâmina", &mut stage.blade, 0. ..=10., "", 0);
                    amount(
                        ui,
                        "Força",
                        &mut stage.pressure,
                        1. ..=f64::from(force),
                        "",
                        0,
                    );
                    amount(
                        ui,
                        "Velocidade",
                        &mut stage.speed,
                        crate::speed::MIN..=speed,
                        "",
                        1,
                    );
                    amount(ui, "Passadas", &mut stage.passes, 1. ..=10., "", 0);
                    if stage.action == Action::Cut
                        && ui
                            .check(&mut stage.auto, "Lâmina automática (AutoBlade)")
                            .changed()
                        && stage.auto
                    {
                        stage.knife = Knife::Standard;
                    }
                });
            });
        }
        if let Some(i) = up {
            cfg.stages.swap(i, i - 1);
        }
        if let Some(i) = remove {
            cfg.stages.remove(i);
        }
        for r in &self.fleet.runs {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(&r.label);
            });
        }
        for line in self.jobs_log.iter().rev().take(4) {
            note(ui, line)
        }
        ui.separator();
        heading(ui, "Fila de produção");
        self.fleet.history.show(ui, &mut self.jobs_log);
        ui.horizontal(|ui| {
            let size = share(ui, 2, 30.);
            ui.add(
                egui::TextEdit::singleline(&mut self.station)
                    .desired_width(size.x - 8.)
                    .min_size(size)
                    .vertical_align(egui::Align::Center),
            )
            .on_hover_text("Nome deste trabalho na fila");
            if push(ui, "Adicionar à fila", true, size).clicked() {
                let batch = self.batch();
                if self.fleet.selection_only && selected_paths(&batch.doc, &batch.setup).is_empty()
                {
                    self.message = "Selecione objetos visíveis compatíveis com as etapas.".into();
                } else {
                    self.fleet.batches.push(batch);
                }
            }
        });
        ui.horizontal(|ui| {
            let size = share(ui, 2, 30.);
            if push(ui, "Salvar fila…", true, size).clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .add_filter("Fila", &["srqueue"])
                    .set_file_name("trabalhos.srqueue")
                    .save_file()
            {
                self.run(|a| queue_file::save(&path, &a.fleet.batches))
            }
            if push(ui, "Carregar fila…", true, size).clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .add_filter("Fila", &["srqueue"])
                    .pick_file()
            {
                self.run(|a| {
                    let list = queue_file::load(&path)?;
                    a.fleet.batches.extend(list);
                    Ok(())
                })
            }
        });
        if !self.fleet.batches.is_empty() {
            note(
                ui,
                "Para várias folhas no mesmo destino, use Enviar por máquina. Confirme cada troca de folha.",
            );
            queue_view::overview(ui, &self.fleet);
            ui.horizontal_wrapped(|ui| {
                for (simulate, ordered, title) in [
                    (true, false, "Simular fila"),
                    (false, false, "Enviar em paralelo"),
                    (false, true, "Enviar por máquina"),
                ] {
                    if ui.button(title).clicked() {
                        self.run(|a| {
                            let list = std::mem::take(&mut a.fleet.batches);
                            let result = a.fleet.dispatch_mode(ui.ctx(), &list, simulate, ordered);
                            a.fleet.batches = list;
                            result
                        });
                    }
                }
            });
        }
        let mut edit = None;
        let count = self.fleet.batches.len();
        for i in 0..count {
            ui.push_id(i, |ui| {
                queue_target::retarget(ui, &mut self.fleet.batches[i], &self.fleet.setup);
                let b = &self.fleet.batches[i];
                let link = LINKS.iter().find(|l| l.0 == b.setup.link);
                ui.label(format!(
                    "{}. {} • {} • {} {}",
                    i + 1,
                    b.name,
                    model_name(&b.setup.model),
                    link.map_or("", |l| l.1),
                    b.setup.address
                ));
                if b.setup.mirror_x {
                    note(ui, "Saída espelhada horizontalmente");
                }
                for (stage, _) in groups(&b.doc, &b.setup) {
                    note(ui, &stage.describe());
                }
                ui.horizontal(|ui| {
                    if crate::shell::edit_sections::act(ui, "Simular").clicked() {
                        self.run(|a| a.fleet.launch(ui.ctx(), a.fleet.batches[i].clone(), true))
                    }
                    if self.fleet.batches[i].setup.link != "Sim"
                        && crate::shell::edit_sections::act(ui, "Enviar").clicked()
                    {
                        self.run(|a| a.fleet.launch(ui.ctx(), a.fleet.batches[i].clone(), false))
                    }
                    if crate::shell::edit_sections::act(ui, "Projeto").clicked()
                        && let Some(path) = rfd::FileDialog::new()
                            .set_file_name(format!("lote-{}.{}", i + 1, output::PROJECT_EXT))
                            .save_file()
                    {
                        self.run(|a| {
                            write_atomic(
                                &path,
                                &output::encode(
                                    &a.fleet.batches[i].doc,
                                    output::PROJECT_EXT,
                                    a.dpi,
                                )?,
                            )
                        })
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    if crate::shell::edit_sections::act_on(ui, i > 0, "Subir").clicked() {
                        edit = Some((i, QueueEdit::Up));
                    }
                    if crate::shell::edit_sections::act_on(ui, i + 1 < count, "Descer").clicked() {
                        edit = Some((i, QueueEdit::Down));
                    }
                    if crate::shell::edit_sections::act(ui, "Duplicar")
                        .on_hover_text(
                            "A cópia mantém o mesmo destino. Envie cada uma separadamente.",
                        )
                        .clicked()
                    {
                        edit = Some((i, QueueEdit::Duplicate));
                    }
                    if crate::shell::edit_sections::act(ui, "Remover").clicked() {
                        edit = Some((i, QueueEdit::Remove));
                    }
                });
            });
        }
        if let Some((i, action)) = edit {
            action.apply(&mut self.fleet.batches, i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cut_preset_roundtrip_offline() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("corte.srcut");
        let mut doc = Doc {
            speed: 7.,
            passes: 3,
            ..Default::default()
        };
        let mut setup = Setup {
            link: "BLE".into(),
            address: "AA:BB:CC:DD:EE:01".into(),
            mirror_x: true,
            inner_first: true,
            optimize_travel: true,
            deduplicate_cuts: true,
            layer: Some(3),
            ..Default::default()
        };
        let mut stage = setup.current(&doc);
        setup.stages.push(stage.clone());
        stage.pause_before = true;
        stage.layer = Some(5);
        stage.speed = 2.;
        setup.stages.push(stage);
        let preset = CutPreset::capture(&doc, &setup);
        preset.save(&path)?;
        let data = fs::read_to_string(&path)?;
        for secret in ["AA:BB", "BLE", "address", "link", "shapes", "Cameo4"] {
            assert!(!data.contains(secret));
        }
        let mut target = Setup {
            link: "USB".into(),
            address: "local".into(),
            model: "Cameo5".into(),
            ..Default::default()
        };
        doc.speed = 1.;
        CutPreset::load(&path)?.apply(&mut doc, &mut target);
        assert_eq!(target.link, "USB");
        assert_eq!(target.address, "local");
        assert_eq!(target.model, "Cameo5");
        assert_eq!(
            serde_json::to_string(&CutPreset::capture(&doc, &target))?,
            data
        );
        let mut legacy: serde_json::Value = serde_json::from_str(&data)?;
        legacy.as_object_mut().unwrap().remove("deduplicate_cuts");
        assert!(!serde_json::from_value::<CutPreset>(legacy)?.deduplicate_cuts);
        target.stages[1].pressure = 99;
        assert!(CutPreset::capture(&doc, &target).save(&path).is_err());
        assert_eq!(fs::read_to_string(&path)?, data);
        for flag in ["disabled", "pause_before"] {
            let mut invalid: serde_json::Value = serde_json::from_str(&data)?;
            invalid["current"][flag] = true.into();
            fs::write(&path, serde_json::to_vec(&invalid)?)?;
            assert!(CutPreset::load(&path).is_err());
        }
        Ok(())
    }
    #[test]
    fn registration_margins_offline() -> Result<()> {
        let mut doc = Doc {
            size: [150., 120.],
            marks: true,
            ..Default::default()
        };
        doc.registration_settings.inset = [16., 19., 24., 11.];
        doc.registration_settings.width = 0.5;
        doc.shapes.push(Shape::new(
            "Registro",
            vec![vec![[60., 60.], [75., 65.]]],
            TEAL,
        ));
        let setup = Setup::default();
        let plan = job(&doc, &setup, true)?;
        assert_eq!(plan.registration, [[16., 19.], [110., 90.]]);
        if std::path::Path::new("target/plotter-libs/usb").exists() {
            run_job(plan)?;
        }
        doc.registration_settings.length = 15.;
        assert!(job(&doc, &setup, true).is_err());
        doc.registration_settings.length = 20.;
        doc.shapes[0].paths[0][0] = [120., 24.];
        assert!(job(&doc, &setup, true).is_err());
        doc.shapes[0].paths[0][0] = [14., 60.];
        assert!(job(&doc, &setup, true).is_err());
        Ok(())
    }
    #[test]
    fn transfer_mirror_offline() -> Result<()> {
        let mut doc = Doc {
            size: [100., 80.],
            ..Default::default()
        };
        let original = vec![[12., 20.], [35., 30.], [12., 20.]];
        doc.shapes
            .push(Shape::new("Transfer", vec![original.clone()], TEAL));
        let mut setup = Setup::default();
        assert_eq!(job(&doc, &setup, true)?.stages[0].paths[0], original);
        setup.mirror_x = true;
        let restored: Setup = serde_json::from_slice(&serde_json::to_vec(&setup)?)?;
        let plan = job(&doc, &restored, true)?;
        assert_eq!(
            plan.passes().next().unwrap().3,
            &vec![[88., 20.], [65., 30.], [88., 20.]]
        );
        if std::path::Path::new("target/plotter-libs/usb").exists() {
            run_job(plan)?;
        }
        assert_eq!(doc.shapes[0].paths[0], original);
        Ok(())
    }
    #[test]
    fn queue_edits_offline() -> Result<()> {
        let mut queue = ["A", "B"]
            .map(|name| Batch {
                name: name.into(),
                doc: Doc::default(),
                setup: Setup::default(),
            })
            .to_vec();
        QueueEdit::Up.apply(&mut queue, 0);
        QueueEdit::Down.apply(&mut queue, 1);
        assert_eq!(queue[0].name, "A");
        QueueEdit::Duplicate.apply(&mut queue, 0);
        assert_eq!(queue[1].name, "A (cópia)");
        queue[1].doc.speed = 9.;
        queue[0].doc.speed = 2.;
        QueueEdit::Down.apply(&mut queue, 1);
        assert_eq!(queue[2].doc.speed, 9.);
        QueueEdit::Up.apply(&mut queue, 1);
        assert_eq!(queue[0].name, "B");
        QueueEdit::Remove.apply(&mut queue, 1);
        let restored: Vec<Batch> = serde_json::from_slice(&serde_json::to_vec(&queue)?)?;
        assert_eq!(restored.len(), 2);
        assert_eq!(restored[0].name, "B");
        assert_eq!(restored[1].name, "A (cópia)");
        Ok(())
    }
    #[test]
    fn selection_only_offline() -> Result<()> {
        let mut app = App::default();
        app.doc.shapes = [10., 20., 30.]
            .map(|x| Shape::new("Linha", vec![vec![[x, 10.], [x, 15.]]], TEAL))
            .to_vec();
        app.sel = vec![2, 0, 2, 999];
        assert_eq!(app.batch().doc.shapes.len(), 3);
        app.fleet.selection_only = true;
        let batch = app.batch();
        let preview = app.cut_document().into_owned();
        app.sel.clear();
        assert!(job(&app.cut_document(), &app.fleet.setup, true).is_err());
        for doc in [&preview, &batch.doc] {
            let planned = job(doc, &batch.setup, true)?;
            assert_eq!(
                planned.stages[0].paths,
                [
                    app.doc.shapes[0].paths[0].clone(),
                    app.doc.shapes[2].paths[0].clone()
                ]
            );
        }
        assert_eq!(app.doc.shapes.len(), 3);
        Ok(())
    }
    #[test]
    fn stage_distances_offline() -> Result<()> {
        let mut doc = Doc {
            passes: 3,
            ..Default::default()
        };
        let paths = vec![
            vec![[10., 10.], [13., 14.]],
            vec![[16., 18.], [19., 18.], [16., 18.]],
        ];
        doc.shapes.push(Shape::new("Trajeto", paths, TEAL));
        let plan = job(&doc, &Setup::default(), true)?;
        // Zero-area path runs first. Three passes of 6 + 5 mm, a 10 mm gap and two 5 mm returns.
        assert_eq!(plan.stages[0].distances_mm(), (33., 20.));
        assert!(plan.stages[0].report(2).contains("Etapa 2 (3×):"));
        Ok(())
    }

    #[test]
    fn coincident_cuts_are_opt_in_and_preserve_passes() -> Result<()> {
        let mut doc = Doc {
            size: [100., 100.],
            speed: 2.,
            passes: 3,
            ..Default::default()
        };
        let line = vec![[10., 5.], [30., 5.]];
        let reverse: Path = line.iter().rev().copied().collect();
        doc.shapes
            .push(Shape::new("Linha", vec![line.clone(), reverse], TEAL));
        let mut setup = Setup {
            mirror_x: true,
            ..Default::default()
        };
        assert_eq!(job(&doc, &setup, true)?.passes().count(), 6);
        setup.deduplicate_cuts = true;
        let restored: Setup = serde_json::from_slice(&serde_json::to_vec(&setup)?)?;
        let plan = job(&doc, &restored, true)?;
        assert_eq!(plan.stages[0].paths, [vec![[90., 5.], [70., 5.]]]);
        assert_eq!(plan.passes().count(), 3);
        assert_eq!(preview_passes(&doc, &restored).len(), 3);
        assert_eq!(selected_paths(&doc, &restored)[0].1, &line);
        assert_eq!(travel_mm(&doc, &restored), 60.);
        assert_eq!(preview_seconds(&doc, &restored), 3.);
        assert_eq!(doc.shapes[0].paths.len(), 2);
        let mut legacy = serde_json::to_value(&setup)?;
        legacy.as_object_mut().unwrap().remove("deduplicate_cuts");
        assert!(!serde_json::from_value::<Setup>(legacy)?.deduplicate_cuts);
        Ok(())
    }

    #[test]
    fn coincident_cuts_respect_stages_holders_and_actions() -> Result<()> {
        let mut doc = Doc::default();
        let line = vec![[10., 10.], [20., 10.]];
        for (layer, holder) in [(1, 0), (1, 1), (1, 2), (2, 1)] {
            let mut shape = Shape::new("Linha", vec![line.clone()], INK);
            shape.layer = layer;
            shape.send_holder = holder;
            doc.shapes.push(shape);
        }
        let mut setup = Setup {
            deduplicate_cuts: true,
            ..Default::default()
        };
        setup.split_current(&doc, GroupBy::Layer);
        let plan = job(&doc, &setup, true)?;
        assert_eq!(
            plan.stages
                .iter()
                .map(|s| (s.stage.holder, s.paths.len()))
                .collect::<Vec<_>>(),
            [(1, 1), (2, 1), (1, 1)]
        );
        // The unfiltered stage would drop layer 2 as a duplicate. It still conflicts.
        setup.stages[0].layer = None;
        assert!(
            job(&doc, &setup, true)
                .err()
                .unwrap()
                .to_string()
                .contains("repete linhas")
        );
        setup.stages.clear();
        for action in [Action::Draw, Action::Score] {
            setup.action = action;
            for shape in &mut doc.shapes {
                shape.action = action;
            }
            let plan = job(&doc, &setup, true)?;
            assert_eq!(plan.passes().count(), 4);
        }
        Ok(())
    }

    #[test]
    fn optimize_travel_offline() -> Result<()> {
        let mut doc = Doc::default();
        let lines = [10., 90., 20.].map(|x| vec![[x, 10.], [x + 1., 10.]]);
        doc.shapes.push(Shape::new("Linhas", lines.to_vec(), TEAL));
        let setup = Setup {
            optimize_travel: true,
            ..Default::default()
        };
        let payload = job(&doc, &setup, true)?;
        assert_eq!(
            payload.stages[0].paths,
            [lines[0].clone(), lines[2].clone(), lines[1].clone()]
        );
        let mut paths = selected_paths(&doc, &Setup::default());
        optimize_travel(&mut paths, &[1, 1, 0]);
        assert_eq!(paths[1].1, &lines[1]);
        Ok(())
    }
    #[test]
    fn nested_paths_across_layers_offline() -> Result<()> {
        let mut doc = Doc {
            size: [100., 100.],
            ..Default::default()
        };
        for (layer, inset) in [(1, 10.), (2, 30.), (3, 20.)] {
            let path = Bounds::between([inset; 2], [100. - inset; 2]).rect();
            let mut shape = Shape::new("Contorno", vec![path], TEAL);
            shape.layer = layer;
            doc.shapes.push(shape);
        }
        let mut setup = Setup::default();
        let order = |cfg: &Setup| {
            selected_paths(&doc, cfg)
                .iter()
                .map(|(s, _)| s.layer)
                .collect::<Vec<_>>()
        };
        assert_eq!(order(&setup), [1, 2, 3]);
        setup.inner_first = true;
        setup.optimize_travel = true;
        assert_eq!(order(&setup), [2, 3, 1]);
        let payload = job(&doc, &setup, true)?;
        assert_eq!(payload.stages[0].paths[0][0], [30.; 2]);
        setup.split_current(&doc, GroupBy::Layer);
        assert_eq!(order(&setup), [1, 2, 3]);
        Ok(())
    }
    #[test]
    fn group_layer_color_offline() {
        let mut doc = Doc::default();
        for (layer, edge) in [(1, TEAL), (1, INK), (2, TEAL), (1, TEAL)] {
            let mut shape = Shape::new("Peça", vec![vec![[20., 20.], [30., 20.]]], INK);
            shape.layer = layer;
            shape.fill = true;
            shape.appearance.edge = Some(edge);
            doc.shapes.push(shape);
        }
        let mut setup = Setup {
            by_line: true,
            ..Default::default()
        };
        setup.split_current(&doc, GroupBy::LayerColor);
        setup.split_current(&doc, GroupBy::LayerColor);
        assert_eq!(
            groups(&doc, &setup)
                .map(|(_, paths)| paths.len())
                .collect::<Vec<_>>(),
            vec![2, 1, 1]
        );
        setup.stages.clear();
        setup.by_line = false;
        setup.layer = Some(1);
        setup.split_current(&doc, GroupBy::LayerColor);
        assert_eq!(setup.stages.len(), 1);
        assert_eq!(selected_paths(&doc, &setup).len(), 3);
    }
    #[test]
    fn group_filters_and_skip_disabled() -> Result<()> {
        let mut doc = Doc {
            size: [100., 80.],
            ..Default::default()
        };
        for (i, color) in [TEAL, INK, TEAL].into_iter().enumerate() {
            let mut shape = Shape::new("Peça", vec![vec![[20., 20.], [30., 20.]]], color);
            shape.layer = i as u32 + 1;
            doc.shapes.push(shape);
        }
        let mut setup = Setup::default();
        setup.split_current(&doc, GroupBy::Color);
        setup.split_current(&doc, GroupBy::Color);
        assert_eq!(setup.stages.len(), 2);
        setup.stages[0].disabled = true;
        assert_eq!(selected_paths(&doc, &setup).len(), 1);
        setup.stages[1].disabled = true;
        assert!(job(&doc, &setup, true).is_err());
        setup.stages.clear();
        setup.split_current(&doc, GroupBy::Layer);
        assert_eq!(job(&doc, &setup, true)?.stages.len(), 3);
        Ok(())
    }
    #[test]
    fn independent_holder_profiles() -> Result<()> {
        let mut doc = Doc::default();
        for holder in [1, 2] {
            let mut s = Shape::new("Teste", vec![vec![[10., 10.], [30., 10.]]], INK);
            s.send_holder = holder;
            doc.shapes.push(s);
        }
        let mut cfg = Setup::default();
        let mut first = HolderProfile::from(&cfg.current(&doc));
        first.passes = 2;
        first.pressure = 11;
        first.speed = 4.;
        first.auto = true;
        let second = HolderProfile {
            auto: false,
            passes: 3,
            pressure: 20,
            speed: 2.,
            ..first.clone()
        };
        cfg.holder_profiles = [Some(first), Some(second)];
        let preset: CutPreset =
            serde_json::from_slice(&serde_json::to_vec(&CutPreset::capture(&doc, &cfg))?)?;
        preset.validate()?;
        let mut restored = Setup::default();
        preset.apply(&mut doc, &mut restored);
        let job1 = job(&doc, &restored, true)?;
        assert_eq!(
            job1.stages
                .iter()
                .map(|op| (
                    op.stage.holder,
                    op.stage.pressure,
                    op.stage.speed,
                    op.stage.passes,
                    op.stage.auto
                ))
                .collect::<Vec<_>>(),
            [(1, 11, 4., 2, true), (2, 20, 2., 3, false)]
        );
        assert_eq!(travel_mm(&doc, &restored), 100.);
        assert_eq!(preview_seconds(&doc, &restored), 4.);
        assert_eq!(preview_passes(&doc, &restored).len(), 5);
        restored.holder_profiles[1].as_mut().unwrap().auto = true;
        assert!(job(&doc, &restored, true).is_err());
        assert!(CutPreset::capture(&doc, &restored).validate().is_err());
        Ok(())
    }
    #[test]
    fn special_blades_add_turning_strokes() -> Result<()> {
        let mut doc = Doc {
            size: [200.; 2],
            passes: 2,
            shapes: vec![Shape::new(
                "Quadrado",
                vec![Bounds::between([50.; 2], [90.; 2]).rect()],
                TEAL,
            )],
            ..Default::default()
        };
        let mut setup = Setup {
            knife: Knife::Rotary,
            corners: true,
            ..Default::default()
        };
        // Rotativa só no suporte 2 e só na linha Cameo 4 em diante.
        assert!(job(&doc, &setup, true).is_err());
        setup.finishing.holder = 2;
        let made = job(&doc, &setup, true)?;
        let stage = &made.stages[0];
        assert_eq!((stage.paths.len(), stage.stage.passes), (2, 1));
        assert!(!stage.stage.corners && stage.paths[0].len() > 40);
        assert_eq!(stage.paths[0], stage.paths[1]);
        assert_eq!(smart_extras(&doc, &setup).0.len(), 5);
        setup.model = "Cameo3".into();
        assert!(job(&doc, &setup, true).is_err());
        setup.model = "Cameo5_Alpha".into();
        // Perto das marcas os traços ficam dentro da área de corte, também espelhados.
        doc.marks = true;
        doc.shapes[0].paths = vec![Bounds::between([35., 60.], [70., 90.]).rect()];
        for mirror in [false, true] {
            setup.mirror_x = mirror;
            job(&doc, &setup, true)?;
        }
        doc.marks = false;
        setup.smart.on = false;
        let plain = job(&doc, &setup, true)?;
        assert_eq!(
            (plain.stages[0].paths[0].len(), plain.stages[0].stage.passes),
            (5, 2)
        );
        // A lâmina vai na predefinição, e arquivos antigos continuam com a comum.
        let preset = CutPreset::capture(&doc, &setup);
        let mut old = serde_json::to_value(&preset)?;
        assert_eq!(old["current"]["knife"], "Rotary");
        old["current"].as_object_mut().unwrap().remove("knife");
        old["current"].as_object_mut().unwrap().remove("smart");
        assert_eq!(
            serde_json::from_value::<CutPreset>(old)?.current.knife,
            Knife::Standard
        );
        // Peça marcada para o outro suporte volta à lâmina comum.
        doc.shapes[0].send_holder = 1;
        assert_eq!(
            job(&doc, &setup, true)?.stages[0].stage.knife,
            Knife::Standard
        );
        Ok(())
    }
    #[test]
    fn special_blades_reach_the_real_driver() -> Result<()> {
        if !std::path::Path::new("target/plotter-libs/usb").exists() {
            return Ok(());
        }
        let doc = Doc {
            size: [200.; 2],
            shapes: vec![Shape::new(
                "Quadrado",
                vec![Bounds::between([50.; 2], [90.; 2]).rect()],
                TEAL,
            )],
            ..Default::default()
        };
        for (knife, holder) in [(Knife::Rotary, 2), (Knife::Kraft, 2), (Knife::Kraft, 1)] {
            let mut setup = Setup {
                knife,
                ..Default::default()
            };
            setup.finishing.holder = holder;
            run_job(job(&doc, &setup, true)?)?;
        }
        // O adaptador recusa por conta própria um modelo sem a ferramenta.
        let mut wrong = job(&doc, &Setup::default(), true)?;
        wrong.stages[0].stage.knife = Knife::Rotary;
        assert!(run_job(wrong).is_err());
        Ok(())
    }
    #[test]
    fn force_speed_and_depth_follow_the_model() -> Result<()> {
        let line = Shape::new("Linha", vec![vec![[20., 20.], [60., 20.]]], TEAL);
        let mut doc = Doc {
            size: [200.; 2],
            shapes: vec![line],
            blade: 4,
            ..Default::default()
        };
        let mut setup = Setup::default();
        for (model, force, speed, auto) in [
            ("Cameo5_Alpha", 40, 30., true),
            ("Cameo5_Alpha_Plus", 40, 30., true),
            ("Cameo5", 33, 30., true),
            ("Cameo4", 33, 30., true),
            ("Cameo3", 33, 10., true),
            ("Portrait4", 33, 10., true),
            ("Cameo2", 33, 10., false),
            ("Portrait", 33, 10., false),
        ] {
            setup.model = model.into();
            setup.mat = auto_mat(model, doc.size).into();
            (doc.pressure, doc.speed) = (force, speed);
            let made = job(&doc, &setup, true)?;
            assert_eq!(made.stages[0].stage.auto, auto, "{model}");
            if std::path::Path::new("target/plotter-libs/usb").exists() {
                run_job(made).with_context(|| model.to_owned())?;
            }
            doc.pressure = force + 1;
            assert!(job(&doc, &setup, true).is_err(), "{model}");
            (doc.pressure, doc.speed) = (force, speed + 0.1);
            assert!(job(&doc, &setup, true).is_err(), "{model}");
        }
        // No suporte 2 e com caneta não há profundidade para a máquina ajustar.
        (setup.model, doc.pressure, doc.speed) = ("Cameo5_Alpha".into(), 10, 0.1);
        setup.finishing.holder = 2;
        assert!(!job(&doc, &setup, true)?.stages[0].stage.auto);
        Ok(())
    }
    #[test]
    fn auto_mat_follows_model_and_media() {
        for (model, size, mat) in [
            ("Cameo4", [210., 297.], "cameo_12x12"),
            ("Cameo5", [304.8, 500.], "cameo_12x24"),
            ("Cameo4", [304.8, 900.], "cameo_12x24"),
            ("Cameo5_Plus", [370., 370.], "cameo_plus_15x15"),
            ("Cameo_Pro_MK-II", [600., 600.], "cameo_pro_24x24"),
            ("Portrait3", [203., 300.], "portrait_8x12"),
            ("Portrait4", [210., 297.], "portrait_8_5x12"),
        ] {
            assert_eq!(auto_mat(model, size), mat, "{model}");
        }
        // Projetos e filas antigos não passam a trocar de base sozinhos.
        let mut old = serde_json::to_value(Setup::default()).unwrap();
        old.as_object_mut().unwrap().remove("auto_mat");
        assert!(!serde_json::from_value::<Setup>(old).unwrap().auto_mat);
    }
    #[test]
    fn per_shape_tools_offline() -> Result<()> {
        let mut doc = Doc::default();
        for holder in [2, 0, 1] {
            let mut shape = Shape::new("Linha", vec![vec![[20., 20.], [30., 20.]]], TEAL);
            shape.send_holder = holder;
            doc.shapes.push(shape);
        }
        let mut setup = Setup {
            auto: true,
            ..Default::default()
        };
        let job1 = job(&doc, &setup, true)?;
        assert_eq!(job1.stages.len(), 2);
        assert_eq!(job1.stages[0].paths.len(), 2);
        assert!(job1.stages[0].stage.auto);
        assert_eq!(job1.stages[1].stage.holder, 2);
        assert!(!job1.stages[1].stage.auto);
        assert_eq!(
            preview_passes(&doc, &setup)
                .iter()
                .map(|p| p.0)
                .collect::<Vec<_>>(),
            [1, 1, 2]
        );
        let mut stage = setup.current(&doc);
        stage.holder = 2;
        stage.auto = false;
        stage.pause_before = true;
        setup.stages.push(stage);
        let job2 = job(&doc, &setup, true)?;
        assert_eq!(job2.stages[0].stage.holder, 2);
        assert_eq!(job2.stages[0].paths.len(), 2);
        assert!(!job2.stages[1].stage.pause_before);
        assert_eq!(job2.stages[1].stage.holder, 1);
        doc.shapes[0].send_holder = 3;
        assert!(job(&doc, &setup, true).is_err());
        Ok(())
    }
    #[test]
    fn pieces_beside_the_sheet_wait() -> Result<()> {
        let q = |x: f64| {
            let b = Bounds::between([x, 20.], [x + 30., 50.]);
            Shape::new("Q", vec![b.rect()], crate::model::INK)
        };
        let mut doc = Doc {
            size: [100.; 2],
            shapes: vec![q(20.), q(140.)],
            ..Default::default()
        };
        let setup = Setup {
            mat: "no_mat".into(),
            ..Default::default()
        };
        assert_eq!(preview_passes(&doc, &setup).len(), 1);
        assert_eq!(job(&doc, &setup, true)?.stages[0].paths.len(), 1);
        // Pela metade ela ainda é da folha, e o envio avisa.
        doc.shapes[1] = q(85.);
        assert!(job(&doc, &setup, true).is_err());
        Ok(())
    }
    #[test]
    fn staged_fleet_offline() -> Result<()> {
        let mut doc = Doc {
            size: [100., 80.],
            ..Default::default()
        };
        let mut pen = Shape::new("Linha", vec![vec![[20., 20.], [30., 20.]]], TEAL);
        pen.action = Action::Draw;
        let cut = Shape::new("Corte", vec![vec![[30., 40.], [50., 40.]]], INK);
        doc.shapes = vec![pen, cut];
        let mut setup = Setup {
            layer: Some(doc.shapes[1].layer),
            ..Default::default()
        };
        let mut second = setup.current(&doc);
        second.holder = 2;
        second.auto = false;
        second.passes = 2;
        second.speed = 3.;
        setup.action = Action::Draw;
        setup.layer = None;
        setup.color = Some(TEAL);
        let mut first = setup.current(&doc);
        first.passes = 1;
        first.speed = 6.;
        setup.stages = vec![first.clone(), second];
        assert_eq!(travel_mm(&doc, &setup), 50.);
        let payload = job(&doc, &setup, true)?;
        assert_eq!(payload.stages[1].stage.speed, 3.);
        assert_eq!(
            payload
                .passes()
                .map(|(s, i, p, _)| (s, i, p))
                .collect::<Vec<_>>(),
            [(0, 0, 1), (1, 0, 1), (1, 0, 2)]
        );
        if std::path::Path::new("target/plotter-libs/usb").exists() {
            let result = run_job(payload)?;
            assert!(result.contains("3 linhas"), "{result}");
        }
        let mut paused = setup.clone();
        paused.stages[1].holder = paused.stages[0].holder;
        assert!(job(&doc, &paused, true).is_err());
        paused.stages[1].pause_before = true;
        paused.finishing.feed = false;
        let split = job(&doc, &paused, true)?;
        assert_eq!(split.parts().len(), 2);
        if std::path::Path::new("target/plotter-libs/usb").exists() {
            assert!(run_job(job(&doc, &paused, true)?)?.contains("Pausa para trocar"));
        }
        paused.finishing.feed = true;
        assert!(job(&doc, &paused, true).is_err());
        setup.stages.push(first);
        assert!(job(&doc, &setup, true).is_err());
        setup.stages.pop();
        setup.link = "BLE".into();
        setup.address = "AA:BB:CC:DD:EE:01".into();
        let batch = Batch {
            name: "Teste".into(),
            doc,
            setup,
        };
        let mut list: Vec<Batch> =
            serde_json::from_slice(&serde_json::to_vec(&[batch.clone(), batch])?)?;
        let mut fleet = Fleet::default();
        list[1].setup.link = "RFCOMM".into();
        list[1].setup.address = "aa-bb-cc-dd-ee-01".into();
        assert!(fleet.prepare(&list, false, false).is_err());
        assert_eq!(fleet.prepare(&list, false, true)?.len(), 2);
        list[1].setup.address = "aa-bb-cc-dd-ee-02".into();
        assert_eq!(fleet.prepare(&list, false, false)?.len(), 2);
        if std::path::Path::new("target/plotter-libs/usb").exists() {
            fleet.dispatch(&egui::Context::default(), &list, true)?;
            assert_eq!(fleet.runs.len(), 2);
            for run in fleet.runs {
                let Finish::Simulated(result) = run.task.join().unwrap()? else {
                    panic!("Resultado inesperado para simulação");
                };
                assert!(result.contains(" linha"), "{result}");
            }
        }
        Ok(())
    }
}
