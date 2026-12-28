// SPDX-License-Identifier: GPL-3.0-or-later
#[path = "library_collections.rs"]
mod collections;
#[path = "library_tags.rs"]
mod tags;
pub(super) use collections::LibraryCollection;
#[path = "recovery.rs"]
pub(crate) mod recovery;
const LIBRARY_EXTENSIONS: &[&str] = &[
    "cisnel", "rustcut", "srust", "studio3", "svg", "dxf", "png", "jpg", "jpeg", "bmp", "webp",
    "gif", "pdf", "ai", "eps", "cdr", "plt", "hpgl", "svgz", "tif", "tiff", "psd", "ora", "pes",
    "dst", "exp", "jef", "xxx",
];
const LIBRARY_SORT: [&str; 5] = ["Nome", "Pasta", "Tipo", "Tamanho", "Modificado"];
use super::*;
use crate::import::studio3::companion_paths;
use crate::shell::edit_sections::{bar, icon_tile};
use crate::ui::primary;
use egui::{Frame, RichText, ScrollArea, TextureHandle, vec2};

#[derive(Default)]
pub struct Workspace {
    pub library: bool,
    pub(crate) folder: Option<PathBuf>,
    filter: String,
    tag_filter: TagFilter,
    filter_name: String,
    collection: Option<String>,
    collection_name: String,
    collection_notice: String,
    file_type: Option<String>,
    file_types: std::collections::BTreeSet<String>,
    pub(crate) branch: Option<PathBuf>,
    new_folder: String,
    rename_folder: String,
    folders: std::collections::BTreeMap<PathBuf, usize>,
    icon_zoom: i32,
    favorites_only: bool,
    list_view: bool,
    tagging: bool,
    batch_tags: String,
    pending_tags: Option<tags::TagPreview>,
    sort_column: usize,
    descending: bool,
    files: Vec<Asset>,
    tabs: Vec<Tab>,
    pub current: usize,
}
#[derive(Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
enum TagFilter {
    #[default]
    All,
    Untagged,
    Selected {
        tags: std::collections::BTreeSet<String>,
        any: bool,
    },
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct LibraryFilter {
    root: PathBuf,
    name: String,
    query: String,
    keywords: TagFilter,
    #[serde(default)]
    collection: Option<String>,
    file_type: Option<String>,
    branch: Option<PathBuf>,
    favorites_only: bool,
}

fn keywords(raw: &str) -> impl Iterator<Item = &str> {
    raw.split(',').map(str::trim).filter(|tag| !tag.is_empty())
}

impl TagFilter {
    fn matches(&self, raw: &str) -> bool {
        match self {
            Self::All => true,
            Self::Untagged => keywords(raw).next().is_none(),
            Self::Selected { tags, any } => {
                let raw = raw.to_lowercase();
                if *any {
                    keywords(&raw).any(|tag| tags.contains(tag))
                } else {
                    tags.iter()
                        .all(|key| keywords(&raw).any(|tag| tag == key.as_str()))
                }
            }
        }
    }
}

struct Asset {
    marked: bool,
    path: PathBuf,
    name: String,
    preview: Option<TextureHandle>,
    attempted: bool,
    bytes: u64,
    modified: Option<std::time::SystemTime>,
}
#[derive(Default)]
struct Tab {
    tab_token: Arc<()>,
    setup: plotter::Setup,
    areas: plotter::Areas,
    layout: tiles::Layout,
    dimensions: Option<(Pt, f64)>,
    media: media::Media,
    doc: Doc,
    saved: Doc,
    file: Option<PathBuf>,
    import_name: Option<String>,
    undo: Vec<Arc<Doc>>,
    redo: Vec<Arc<Doc>>,
    selected: Vec<usize>,
    zoom: f32,
    pan: Vec2,
    view_turns: u8,
    layer: u32,
}
impl Tab {
    fn name(&self) -> Option<String> {
        self.file
            .as_ref()
            .and_then(|f| f.file_stem())
            .map(|s| s.to_string_lossy().to_string())
            .or_else(|| self.import_name.clone())
    }
    pub(crate) fn glance(&self) -> (&Doc, Option<&PathBuf>, bool) {
        (&self.doc, self.file.as_ref(), self.doc != self.saved)
    }
    fn label(&self, i: usize) -> String {
        let name = self
            .name()
            .unwrap_or_else(|| format!("Sem título-{}", i + 1));
        format!("{name}{}", if self.saved != self.doc { " *" } else { "" })
    }
}
impl App {
    fn swap_tab(&mut self, tab: &mut Tab) {
        use std::mem::swap;
        self.close_studio();
        self.arte.leave_board();
        self.remember_view();
        swap(&mut self.tab_token, &mut tab.tab_token);
        swap(&mut self.doc, &mut tab.doc);
        swap(&mut self.saved, &mut tab.saved);
        swap(&mut self.file, &mut tab.file);
        swap(&mut self.import_name, &mut tab.import_name);
        swap(&mut self.undo, &mut tab.undo);
        swap(&mut self.redo, &mut tab.redo);
        swap(&mut self.sel, &mut tab.selected);
        swap(&mut self.zoom, &mut tab.zoom);
        swap(&mut self.pan, &mut tab.pan);
        swap(&mut self.desktop.view_turns, &mut tab.view_turns);
        swap(&mut self.layer, &mut tab.layer);
        let dimensions = tab
            .dimensions
            .replace((self.tile, self.overlap))
            .unwrap_or(([210., 297.], 5.));
        (self.tile, self.overlap) = dimensions;
        swap(&mut self.layout, &mut tab.layout);
        swap(&mut self.media, &mut tab.media);
        swap(&mut self.fleet.setup, &mut tab.setup);
        swap(&mut self.areas, &mut tab.areas);
        self.gesture = None;
        self.pen = Default::default();
        self.images.calibration = None;
        self.util.magnet = None;
        self.tool = Tool::Select;
        self.panel = Panel::Page;
        self.workspace.library = false;
    }
    pub fn activate(&mut self, index: usize) {
        if self.workspace.current == index || index > self.workspace.tabs.len() {
            return;
        }
        let old = self.workspace.current;
        let mut tab = self
            .workspace
            .tabs
            .remove(if index > old { index - 1 } else { index });
        self.swap_tab(&mut tab);
        self.workspace
            .tabs
            .insert(if index < old { old - 1 } else { old }, tab);
        self.workspace.current = index;
    }
    pub fn new_tab(&mut self, doc: Doc, path: Option<PathBuf>) {
        self.settings.machine_model = Some(self.fleet.setup.model.clone());
        let mut current = Tab::default();
        self.swap_tab(&mut current);
        self.workspace.tabs.insert(self.workspace.current, current);
        self.workspace.current = self.workspace.tabs.len();
        self.restore_machine();
        self.reset(doc, path);
        self.workspace.library = false;
    }
    pub fn close_tab(&mut self) {
        if !self.discard() {
            return;
        }
        if self.workspace.tabs.is_empty() {
            self.remember_view();
            self.reset(self.blank_doc(), None);
            return;
        }
        let i = self.workspace.current.min(self.workspace.tabs.len() - 1);
        let mut other = self.workspace.tabs.remove(i);
        self.swap_tab(&mut other);
        self.workspace.current = i;
    }
    pub fn allow_exit(&self) -> bool {
        let n = usize::from(self.doc != self.saved)
            + self
                .workspace
                .tabs
                .iter()
                .filter(|t| t.doc != t.saved)
                .count();
        n == 0
            || rfd::MessageDialog::new()
                .set_title("Fechar o Cisnel")
                .set_description(format!(
                    "Fechar sem salvar as mudanças de {}?",
                    crate::ui::count(n, "projeto", "projetos")
                ))
                .set_buttons(rfd::MessageButtons::YesNo)
                .show()
                == rfd::MessageDialogResult::Yes
    }
    pub fn other_file(&self, path: &std::path::Path) -> Option<usize> {
        let path = path.canonicalize().ok()?;
        self.workspace
            .tabs
            .iter()
            .position(|t| {
                t.file.as_ref().and_then(|p| p.canonicalize().ok()).as_ref() == Some(&path)
            })
            .map(|i| {
                if i >= self.workspace.current {
                    i + 1
                } else {
                    i
                }
            })
    }
    pub(crate) fn tab_count(&self) -> usize {
        self.workspace.tabs.len() + 1
    }
    /// Página, arquivo e se falta salvar, de uma aba qualquer.
    pub(crate) fn open_tab(&self, index: usize) -> (&Doc, Option<&PathBuf>, bool) {
        let now = self.workspace.current;
        if index == now {
            return (&self.doc, self.file.as_ref(), self.doc != self.saved);
        }
        self.workspace.tabs[index - usize::from(index > now)].glance()
    }
    pub(crate) fn tab_title(&self, index: usize) -> String {
        let active = self.workspace.current;
        if index != active {
            return self.workspace.tabs[index - usize::from(index > active)].label(index);
        }
        let name = self
            .document_name()
            .unwrap_or_else(|| format!("Sem título-{}", index + 1));
        format!("{name}{}", if self.saved != self.doc { " *" } else { "" })
    }
    fn rename_library_folder(&mut self) -> Result<()> {
        let w = &mut self.workspace;
        let old = w.branch.clone().context("Selecione uma subpasta")?;
        let root = w.folder.as_ref().context("Escolha uma biblioteca")?;
        ensure!(
            old != *root
                && old.starts_with(root)
                && w.folders.contains_key(&old)
                && old.symlink_metadata()?.is_dir(),
            "Selecione uma subpasta local"
        );
        let name = w.rename_folder.trim();
        validate_library_name(name)?;
        let new = old.with_file_name(name);
        self.rename_library_item(old, new.clone())?;
        if self.workspace.sort_column == 1 {
            self.workspace.sort_files();
        }
        self.workspace.branch = Some(new);
        self.workspace.rename_folder.clear();
        Ok(())
    }

    fn rename_library_file(&mut self, old: PathBuf, stem: &str) -> Result<()> {
        ensure!(
            self.workspace.files.iter().any(|asset| asset.path == old)
                && old.symlink_metadata()?.is_file(),
            "Selecione um arquivo local"
        );
        let stem = stem.trim();
        validate_library_name(stem)?;
        let mut name = std::ffi::OsString::from(stem);
        name.push(".");
        name.push(old.extension().context("Arquivo sem extensão")?);
        let new = old.with_file_name(name);
        self.rename_library_item(old, new)?;
        if self.workspace.sort_column == 0 {
            self.workspace.sort_files();
        }
        Ok(())
    }

    pub(crate) fn pick_library_files(&mut self) {
        if let Some(paths) = rfd::FileDialog::new()
            .add_filter("Biblioteca", LIBRARY_EXTENSIONS)
            .pick_files()
        {
            self.run(|app| app.import_library_files(paths));
        }
    }
    fn import_library_files(&mut self, paths: Vec<PathBuf>) -> Result<()> {
        let w = &mut self.workspace;
        let root = w.folder.clone().context("Escolha uma biblioteca")?;
        let dir = w.branch.as_ref().unwrap_or(&root);
        ensure!(
            (dir == &root || w.folders.contains_key(dir))
                && dir.canonicalize()?.starts_with(root.canonicalize()?),
            "Pasta fora da biblioteca"
        );
        let mut failures = Vec::new();
        let mut copied = 0;
        for src in paths {
            let result = (|| -> Result<()> {
                let ext = src
                    .extension()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_ascii_lowercase();
                ensure!(
                    LIBRARY_EXTENSIONS.contains(&ext.as_str()),
                    "Formato não suportado"
                );
                let dst = dir.join(src.file_name().context("Nome inválido")?);
                ensure!(
                    !self.settings.tags.contains_key(&dst)
                        && !self.settings.favorites.contains(&dst),
                    "Destino já possui metadados"
                );
                copy_library_asset(&src, &dst)?;
                Ok(())
            })();
            match result {
                Ok(()) => copied += 1,
                Err(err) => failures.push(format!(
                    "{}: {}",
                    src.display(),
                    crate::plain::explain(&err)
                )),
            }
        }
        if copied > 0 {
            w.list(root)?;
        }
        ensure!(
            failures.is_empty(),
            "Copiados: {copied}. Falhas:\n{}",
            failures.join("\n")
        );
        Ok(())
    }

    fn duplicate_library_file(&mut self, old: PathBuf) -> Result<()> {
        let w = &mut self.workspace;
        let root = w.folder.as_ref().context("Escolha uma biblioteca")?;
        ensure!(
            w.files.iter().any(|f| f.path == old)
                && old.symlink_metadata()?.is_file()
                && old.canonicalize()?.starts_with(root.canonicalize()?),
            "Selecione um arquivo local"
        );
        let parent = old.parent().context("Pasta inválida")?;
        let ext = old.extension().context("Arquivo sem extensão")?;
        let studio = ext.eq_ignore_ascii_case("studio3");
        let mut index = 1u64;
        let new = loop {
            let mut name = old.file_stem().context("Nome inválido")?.to_owned();
            name.push(" - Cópia");
            if index > 1 {
                name.push(format!(" ({index})"));
            }
            name.push(".");
            name.push(ext);
            let path = parent.join(name);
            if !path.try_exists()?
                && !self.settings.tags.contains_key(&path)
                && !self.settings.favorites.contains(&path)
                && !(studio && has_companion(&path)?)
            {
                break path;
            }
            index += 1;
        };
        let meta = copy_library_asset(&old, &new)?;
        if let Some(tags) = self.settings.tags.get(&old).cloned() {
            self.settings.tags.insert(new.clone(), tags);
        }
        for (dir, count) in &mut w.folders {
            if new.starts_with(dir) {
                *count += 1;
            }
        }
        w.files.push(Asset {
            name: new
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            path: new,
            bytes: meta.len(),
            modified: meta.modified().ok(),
            preview: None,
            attempted: false,
            marked: false,
        });
        w.sort_files();
        Ok(())
    }

    fn move_library_file(&mut self, old: PathBuf, folder: PathBuf) -> Result<()> {
        let w = &self.workspace;
        let root = w.folder.as_ref().context("Escolha uma biblioteca")?;
        ensure!(
            w.files.iter().any(|f| f.path == old) && old.symlink_metadata()?.is_file(),
            "Selecione um arquivo local"
        );
        ensure!(
            w.folders.contains_key(&folder)
                && folder.is_dir()
                && folder.canonicalize()?.starts_with(root.canonicalize()?)
                && old.canonicalize()?.starts_with(root.canonicalize()?),
            "Escolha uma pasta desta biblioteca"
        );
        let new = folder.join(old.file_name().context("Arquivo inválido")?);
        self.rename_library_item(old.clone(), new.clone())?;
        let w = &mut self.workspace;
        for (dir, count) in &mut w.folders {
            if old.starts_with(dir) {
                *count -= 1;
            }
            if new.starts_with(dir) {
                *count += 1;
            }
        }
        if w.sort_column == 1 {
            w.sort_files();
        }
        Ok(())
    }

    fn rename_library_item(&mut self, old: PathBuf, new: PathBuf) -> Result<()> {
        let w = &mut self.workspace;
        ensure!(!new.try_exists()?, "Já existe um item com esse nome");
        let remap = |path: PathBuf| match path.strip_prefix(&old) {
            Ok(rest) if rest.as_os_str().is_empty() => new.clone(),
            Ok(rest) => new.join(rest),
            Err(_) => path,
        };
        let settings = &mut self.settings;
        ensure!(
            !settings.tags.keys().any(|path| path.starts_with(&new)),
            "O destino já possui palavras-chave na biblioteca"
        );
        let studio = old
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("studio3"))
            && old.is_file();
        let mut moves = Vec::new();
        if studio {
            ensure!(
                !has_companion(&new)?,
                "Já existe um arquivo auxiliar no destino"
            );
            for pair in companion_paths(&old).into_iter().zip(companion_paths(&new)) {
                if pair.0.try_exists()? {
                    ensure!(
                        pair.0.symlink_metadata()?.is_file(),
                        "Arquivo auxiliar inválido"
                    );
                    moves.push(pair);
                }
            }
        }
        // A arte vai por último. Se algo falhar, o que já andou volta.
        moves.push((old.clone(), new.clone()));
        for (i, (src, dst)) in moves.iter().enumerate() {
            let Err(error) = move_library_item(src, dst) else {
                continue;
            };
            for (src, dst) in moves[..i].iter().rev() {
                move_library_item(dst, src).with_context(|| {
                    format!(
                        "{error:#}. Falha ao restaurar o arquivo auxiliar de {} para {}",
                        dst.display(),
                        src.display()
                    )
                })?;
            }
            return Err(error);
        }
        for group in &mut settings.collections {
            group.root = remap(std::mem::take(&mut group.root));
            group.files = std::mem::take(&mut group.files)
                .into_iter()
                .map(remap)
                .collect();
        }
        for filter in &mut settings.library_filters {
            filter.root = remap(std::mem::take(&mut filter.root));
            filter.branch = filter.branch.take().map(remap);
        }
        for path in &mut settings.recent {
            *path = remap(std::mem::take(path));
        }
        for paths in [&mut settings.favorites, &mut settings.library_roots] {
            *paths = std::mem::take(paths).into_iter().map(remap).collect();
        }
        settings.tags = std::mem::take(&mut settings.tags)
            .into_iter()
            .map(|(path, tags)| (remap(path), tags))
            .collect();
        w.folders = std::mem::take(&mut w.folders)
            .into_iter()
            .map(|(path, count)| (remap(path), count))
            .collect();
        for asset in &mut w.files {
            if asset.path == old {
                asset.name = new
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
            }
            asset.path = remap(std::mem::take(&mut asset.path));
        }
        for file in w
            .tabs
            .iter_mut()
            .map(|tab| &mut tab.file)
            .chain([&mut self.file])
        {
            *file = file.take().map(remap);
        }

        Ok(())
    }

    pub fn library(&mut self, ctx: &egui::Context) {
        let mut chosen = None;
        let mut file_action = None;
        let mut insert = false;
        let mut switch = None;
        let mut create = false;
        let mut rename = false;
        if self.workspace.folder.is_some() || !self.settings.library_roots.is_empty() {
            egui::SidePanel::left("library_tree")
                .default_width(215.)
                .width_range(145.0..=360.)
                .frame(Frame::side_top_panel(&ctx.style()).fill(theme::faixa()))
                .show(ctx, |ui| {
                    ui.spacing_mut().item_spacing = vec2(6., 5.);
                    // Sem isto a coluna encolheria até o tamanho do conteúdo.
                    ui.set_min_width(ui.available_width());
                    crate::ui::heading(ui, "Minhas bibliotecas");
                    let mut remove = None;
                    ScrollArea::vertical()
                        .id_salt("roots")
                        .max_height(132.)
                        .show(ui, |ui| {
                            for path in &self.settings.library_roots {
                                ui.horizontal(|ui| {
                                    let on = self.workspace.folder.as_ref() == Some(path);
                                    let name = path
                                        .file_name()
                                        .unwrap_or(path.as_os_str())
                                        .to_string_lossy();
                                    let width = ui.available_width() - 30.;
                                    let icon = crate::icons::Icon::Close;
                                    let row = folder_row(ui, width, &name, on);
                                    let (tip, size) =
                                        ("Desafixar sem apagar arquivos", vec2(24., 24.));
                                    if icon_tile(ui, icon, tip, true, false, size) {
                                        remove = Some(path.clone());
                                    }
                                    if row.on_hover_text(path.display().to_string()).clicked() {
                                        switch = Some(path.clone());
                                    }
                                });
                            }
                            crate::theme::follow_focus(ui);
                        });
                    if let Some(path) = remove {
                        self.settings.library_roots.remove(&path);
                    }
                    let Some(root) = self.workspace.folder.clone() else {
                        return;
                    };
                    if !self.settings.library_roots.contains(&root)
                        && bar(ui, "+ Fixar pasta atual", true).clicked()
                    {
                        self.settings.library_roots.insert(root.clone());
                    }
                    ui.separator();
                    let w = &mut self.workspace;
                    let all = format!("Todos os desenhos ({})", w.files.len());
                    let wide = ui.available_width();
                    if folder_row(ui, wide, &all, w.branch.is_none() && !w.favorites_only).clicked()
                    {
                        w.branch = None;
                        w.favorites_only = false;
                    }
                    if folder_row(ui, wide, "★ Favoritos", w.favorites_only).clicked() {
                        w.branch = None;
                        w.favorites_only = true;
                    }
                    ui.separator();
                    crate::ui::heading(ui, "Pastas");
                    ui.collapsing("Nova subpasta", |ui| {
                        let parent = w.branch.as_ref().unwrap_or(&root);
                        ui.label(format!("Criar em {}", parent.display()));
                        let edit = ui.add(
                            egui::TextEdit::singleline(&mut w.new_folder)
                                .hint_text("Nome da pasta")
                                .desired_width(f32::INFINITY),
                        );
                        let enabled = !w.new_folder.trim().is_empty();
                        create = crate::shell::edit_sections::act_on(ui, enabled, "Criar pasta")
                            .clicked()
                            || (enabled
                                && edit.lost_focus()
                                && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                    });
                    if let Some(dir) = &w.branch
                        && dir != &root
                    {
                        ui.push_id(dir, |ui| {
                            ui.collapsing("Renomear pasta", |ui| {
                                ui.label(format!("Pasta no disco: {}", dir.display()));
                                ui.add(
                                    egui::TextEdit::singleline(&mut w.rename_folder)
                                        .hint_text("Novo nome")
                                        .desired_width(f32::INFINITY),
                                );
                                rename = crate::shell::edit_sections::act_on(
                                    ui,
                                    !w.rename_folder.trim().is_empty(),
                                    "Confirmar renomeação",
                                )
                                .clicked();
                            });
                        });
                    }
                    ScrollArea::vertical()
                        .id_salt("library_paths")
                        .show(ui, |ui| {
                            for (dir, count) in &w.folders {
                                let depth = dir
                                    .strip_prefix(&root)
                                    .map_or(0, |p| p.components().count());
                                ui.horizontal(|ui| {
                                    ui.add_space(depth as f32 * 13.);
                                    let name = dir
                                        .file_name()
                                        .unwrap_or(dir.as_os_str())
                                        .to_string_lossy();
                                    let on = w.branch.as_ref() == Some(dir);
                                    let wide = ui.available_width().max(90.);
                                    if folder_row(ui, wide, &format!("{name} ({count})"), on)
                                        .on_hover_text(dir.display().to_string())
                                        .clicked()
                                    {
                                        w.rename_folder.clear();
                                        w.branch = Some(dir.clone());
                                        w.favorites_only = false;
                                    }
                                });
                            }
                            crate::theme::follow_focus(ui);
                        });
                });
        }
        if rename {
            self.run(Self::rename_library_folder);
        }
        if create {
            self.run(|a| a.workspace.create_subfolder());
        }
        if let Some(path) = switch {
            self.run(|a| a.workspace.list(path));
        }
        egui::CentralPanel::default().frame(Frame::new().fill(theme::area()).inner_margin(10)).show(ctx,|ui|{
 crate::motion::appear(ui);
 ui.horizontal_wrapped(|ui|{
 for (on,icon,tip) in [(false,crate::icons::Icon::Tiles,"Ícones"),(true,crate::icons::Icon::List,"Lista")]{
 if icon_tile(ui,icon,tip,true,self.workspace.list_view==on,vec2(30.,28.)){self.workspace.list_view=on;}
 }
 ui.add_space(8.);
 ui.add(egui::TextEdit::singleline(&mut self.workspace.filter).desired_width((ui.available_width()-360.).clamp(120.,230.)).min_size(vec2(0.,28.)).vertical_align(egui::Align::Center).hint_text("Nome, pasta ou palavra-chave")).on_hover_text("Combine termos separados por espaços. Todos devem aparecer nos resultados.");
 if !self.workspace.file_types.is_empty() {
    let w = &mut self.workspace;
    egui::ComboBox::from_id_salt("library_file_type")
        .selected_text(w.file_type.as_deref().unwrap_or("Todos os tipos"))
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut w.file_type, None, "Todos os tipos");
            for ext in &w.file_types {
                ui.selectable_value(&mut w.file_type, Some(ext.clone()), ext);
            }
        });
 }
 if self.workspace.folder.is_some() {
    self.workspace.tag_filter_menu(ui, &self.settings);
    self.workspace.collections_menu(ui, &mut self.settings);
    self.workspace.saved_filters_menu(ui, &mut self.settings);
 }
 });
 ui.horizontal_wrapped(|ui|{
 if primary(ui,"Escolher pasta") && let Some(dir)=rfd::FileDialog::new().pick_folder(){self.run(|a|a.workspace.list(dir))}
 if crate::shell::edit_sections::act_on(ui, self.workspace.folder.is_some(), "Importar arquivos…")
     .on_hover_text("Copiar para a pasta exibida sem substituir arquivos existentes").clicked()
     && let Some(paths) = rfd::FileDialog::new().add_filter("Biblioteca", LIBRARY_EXTENSIONS).pick_files()
 {
     self.run(|app| app.import_library_files(paths));
 }
 if crate::shell::edit_sections::act(ui, "Atualizar").clicked() && let Some(dir)=self.workspace.folder.clone(){self.run(|a|a.workspace.list(dir))}

 if crate::shell::edit_sections::act(ui, "Voltar ao editor").clicked(){self.workspace.library=false;}
 if !self.workspace.list_view {ui.add_space(6.);ui.spacing_mut().slider_width=84.;ui.add(egui::Slider::new(&mut self.workspace.icon_zoom,-60..=100).show_value(false)).on_hover_text("Tamanho das miniaturas");}
 });
 if let Some(dir)=self.workspace.branch.as_ref().or(self.workspace.folder.as_ref()){ui.label(dir.display().to_string());}
 ui.separator();
 if self.workspace.folder.is_none(){
 ui.add_space(45.);
 ui.vertical_centered(|ui|{
 ui.heading("Escolha uma pasta de projetos ou artes.");
 ui.label("As miniaturas são geradas localmente. Clique para abrir ou inserir uma arte.");
 });
 return
 }
 if self.workspace.list_view{
 ui.horizontal(|ui|{
 for (i,name) in LIBRARY_SORT.into_iter().enumerate(){
 let head=ui.add_sized([[242.,212.,96.,112.,176.][i],26.],egui::Button::new(name));
 if self.workspace.sort_column==i{
 let icon=if self.workspace.descending{crate::icons::Icon::ArrowDown}else{crate::icons::Icon::ArrowUp};
 crate::icons::paint(ui.painter(),head.rect.right_center()-vec2(14.,0.),12.,icon,theme::t(ui).tinta);
 }
 if head.clicked(){
 self.workspace.descending=self.workspace.sort_column==i&&!self.workspace.descending;
 self.workspace.sort_column=i;
 self.workspace.sort_files();
 }
 }
 });
 }
 if !self.workspace.list_view {
    let w = &mut self.workspace;
    ui.horizontal_wrapped(|ui| {
        let previous = (w.sort_column, w.descending);
        egui::ComboBox::from_id_salt("library_sort")
            .selected_text(format!("Ordenar por {}", LIBRARY_SORT[w.sort_column]))
            .show_ui(ui, |ui| {
                for (column, label) in LIBRARY_SORT.into_iter().enumerate() {
                    ui.selectable_value(&mut w.sort_column, column, label);
                }
            });
        ui.selectable_value(&mut w.descending, false, "Crescente");
        ui.selectable_value(&mut w.descending, true, "Decrescente");
        if previous != (w.sort_column, w.descending) {
            w.sort_files();
        }
    });
 }
 let active=self.workspace.filtered(&self.settings);
 self.workspace.tag_toolbar(ui, &active, &mut self.settings);
 let side=174.+self.workspace.icon_zoom as f32;
 ui.label(if active.len()==1{"1 resultado".to_string()}else{format!("{} resultados",active.len())});
 let columns=(ui.available_width()/(side+ui.spacing().item_spacing.x)).floor().max(1.) as usize;
 if active.is_empty(){ui.label("Nenhum arquivo encontrado.");}
 if self.workspace.list_view{
 ScrollArea::vertical().id_salt("list").show_rows(ui,26.,active.len(),|ui,rows|{
 for row in rows{
 let f=&mut self.workspace.files[active[row]];
 ui.horizontal(|ui|{
 let response=crate::ui::name_row(ui,242.,crate::ui::option(ui,&f.name,f.marked).truncate().frame(f.marked)).on_hover_text(f.path.display().to_string());response.context_menu(|ui|asset_menu(ui,&mut self.settings,&f.path,&mut chosen,&mut insert,&self.workspace.folders,&mut file_action));if response.clicked(){if self.workspace.tagging { f.marked = !f.marked; } else { chosen=Some(f.path.clone()) }}
 let parent=f.path.parent().and_then(|p|p.file_name()).unwrap_or_default().to_string_lossy();
 ui.add_sized([212.,24.],egui::Label::new(parent.as_ref()).truncate());
 ui.add_sized([96.,24.],egui::Label::new(f.path.extension().unwrap_or_default().to_string_lossy().to_uppercase()));
 ui.add_sized([112.,24.],egui::Label::new(format!("{:.1} KiB",f.bytes as f64/1024.)));
 let age=f.modified.and_then(|t|t.elapsed().ok()).map(|t|match t.as_secs(){0..=59=>"agora".to_string(),n@60..=3599=>format!("há {} min",n/60),n@3600..=86399=>format!("há {} h",n/3600),n=>format!("há {} dia(s)",n/86400)}).unwrap_or_default();
 ui.add_sized([176.,24.],egui::Label::new(age));
 });
 }
 });
 return;
 }
 let mut remaining=2;
 ScrollArea::vertical().show_rows(ui,side,active.len().div_ceil(columns),|ui,rows|{
 for row in rows{
 ui.horizontal(|ui|{
 for &i in active.iter().skip(row*columns).take(columns){
 let file=&mut self.workspace.files[i];
 if !file.attempted && remaining>0{
 remaining-=1;file.attempted=true;
 file.preview=thumbnail(ctx,&file.path).ok();ctx.request_repaint();
 }
 ui.push_id(i,|ui|{
 let (rect,click)=ui.allocate_exact_size(vec2(side,side-4.),egui::Sense::click());
 let paint=ui.painter();
 let c=theme::t(ui);
 let hot=crate::motion::fade(ui.ctx(),click.id.with("ponteiro"),file.marked || click.hovered());
 theme::lifted(ui,rect,hot);
 let center=rect.center()-vec2(0.,15.);
 if let Some(tex)=&file.preview{
 let size=tex.size_vec2();
 let area=egui::Rect::from_center_size(center,size*((side-56.)/size.max_elem()));
 // A arte é papel: fundo branco nos dois temas.
 paint.rect_filled(area,0.,theme::CLARO.painel);
 paint.image(tex.id(),area,egui::Rect::from_min_max(egui::Pos2::ZERO,egui::pos2(1.,1.)),egui::Color32::WHITE);
 }else{
 paint.text(center,egui::Align2::CENTER_CENTER,file.path.extension().unwrap_or_default().to_string_lossy().to_uppercase(),egui::FontId::proportional(16.),c.apoio);
 }
 let cap=(side/7.) as usize;let caption=if file.name.chars().count()>cap{format!("{}…",file.name.chars().take(cap-1).collect::<String>())}else{file.name.clone()};
 paint.text(rect.center_bottom()-vec2(0.,19.),egui::Align2::CENTER_CENTER,caption,egui::FontId::proportional(12.),c.tinta);
 if self.settings.favorites.contains(&file.path){paint.text(rect.left_top()+vec2(12.,12.),egui::Align2::CENTER_CENTER,"★",egui::FontId::proportional(17.),c.primaria);}
 if file.marked {paint.text(rect.right_top()+vec2(-14.,14.),egui::Align2::CENTER_CENTER,"✔",egui::FontId::proportional(20.),c.primaria);}
 click.context_menu(|ui|asset_menu(ui,&mut self.settings,&file.path,&mut chosen,&mut insert,&self.workspace.folders,&mut file_action));
 if click.on_hover_text(file.path.display().to_string()).clicked(){if self.workspace.tagging {file.marked = !file.marked;} else {chosen=Some(file.path.clone());}}
 });
 }
 });
 }
 });
 });
        match file_action {
            Some(FileAction::Rename(path, stem)) => {
                self.run(|a| a.rename_library_file(path, &stem))
            }
            Some(FileAction::Duplicate(path)) => self.run(|a| a.duplicate_library_file(path)),
            Some(FileAction::Move(path, dir)) => self.run(|a| a.move_library_file(path, dir)),
            None => {}
        }
        if let Some(file) = chosen {
            self.run(|a| a.load_later(file, insert))
        }
    }
}
/// Pasta da lista lateral: a linha inteira responde ao clique.
fn folder_row(ui: &mut egui::Ui, width: f32, name: &str, on: bool) -> egui::Response {
    crate::ui::name_row(
        ui,
        width,
        crate::ui::option(ui, name, on).frame(on).truncate(),
    )
}
enum FileAction {
    Duplicate(PathBuf),
    Rename(PathBuf, String),
    Move(PathBuf, PathBuf),
}
fn asset_menu(
    ui: &mut egui::Ui,
    settings: &mut settings::Settings,
    path: &std::path::Path,
    chosen: &mut Option<PathBuf>,
    insert: &mut bool,
    folders: &std::collections::BTreeMap<PathBuf, usize>,
    action: &mut Option<FileAction>,
) {
    for (label, merge) in [("Abrir", false), ("Inserir no documento atual", true)] {
        if ui.button(label).clicked() {
            *chosen = Some(path.to_owned());
            *insert = merge;
            ui.close_menu();
        }
    }
    if ui.button("Duplicar arquivo").clicked() {
        *action = Some(FileAction::Duplicate(path.to_owned()));
        ui.close_menu();
    }
    if folders.len() > 1 {
        ui.menu_button("Mover para pasta", |ui| {
            ScrollArea::vertical().max_height(260.).show(ui, |ui| {
                for dir in folders
                    .keys()
                    .filter(|dir| Some(dir.as_path()) != path.parent())
                {
                    if ui.button(dir.display().to_string()).clicked() {
                        *action = Some(FileAction::Move(path.to_owned(), dir.clone()));
                        ui.close_menu();
                    }
                }
                crate::theme::follow_focus(ui);
            });
        });
    }
    ui.menu_button("Renomear arquivo", |ui| {
        let key = ui.make_persistent_id(("asset_name", path));
        let original = path.file_stem().unwrap_or_default().to_string_lossy();
        let mut stem = ui
            .data_mut(|data| data.get_temp::<String>(key))
            .unwrap_or_else(|| original.to_string());
        ui.label(path.display().to_string());
        ui.horizontal(|ui| {
            if ui.text_edit_singleline(&mut stem).changed() {
                ui.data_mut(|data| data.insert_temp(key, stem.clone()));
            }
            ui.label(format!(
                ".{}",
                path.extension().unwrap_or_default().to_string_lossy()
            ));
        });
        if crate::shell::edit_sections::act_on(
            ui,
            !stem.trim().is_empty() && stem.trim() != original,
            "Confirmar renomeação",
        )
        .clicked()
        {
            *action = Some(FileAction::Rename(path.to_owned(), stem));
            ui.data_mut(|data| data.remove::<String>(key));
            ui.close_menu();
        }
    });
    let mut favorite = settings.favorites.contains(path);
    if ui.check(&mut favorite, "Favorito").changed() {
        if favorite {
            settings.favorites.insert(path.to_owned());
        } else {
            settings.favorites.remove(path);
        }
    }
    ui.label("Categorias e palavras-chave");
    let mut tags = settings.tags.get(path).cloned().unwrap_or_default();
    if ui.text_edit_singleline(&mut tags).changed() {
        if tags.is_empty() {
            settings.tags.remove(path);
        } else {
            settings.tags.insert(path.to_owned(), tags);
        }
    }
}
impl Workspace {
    fn tag_toolbar(
        &mut self,
        ui: &mut egui::Ui,
        active: &[usize],
        settings: &mut settings::Settings,
    ) {
        ui.horizontal_wrapped(|ui| {
            if ui
                .toggle_value(&mut self.tagging, "Ações em lote")
                .changed()
            {
                self.batch_tags.clear();
                for file in &mut self.files {
                    file.marked = false;
                }
            }
            if !self.tagging {
                return;
            }
            // Filtering produces indices in display order. Drop hidden selections.
            let mut visible = active.iter().copied().peekable();
            for (i, file) in self.files.iter_mut().enumerate() {
                if visible.next_if_eq(&i).is_none() {
                    file.marked = false;
                }
            }
            if crate::shell::edit_sections::act(ui, "Selecionar resultados").clicked() {
                for &i in active {
                    self.files[i].marked = true;
                }
            }
            if crate::shell::edit_sections::act(ui, "Limpar seleção").clicked() {
                for &i in active {
                    self.files[i].marked = false;
                }
            }
            let count = active.iter().filter(|&&i| self.files[i].marked).count();
            ui.label(format!("Selecionados: {count}"));
            self.collection_actions(ui, settings, active, count);
            ui.add(
                egui::TextEdit::singleline(&mut self.batch_tags)
                    .hint_text("Separe por vírgulas")
                    .desired_width(190.),
            );
            for (label, add) in [
                ("Adicionar aos favoritos", true),
                ("Remover dos favoritos", false),
            ] {
                if ui
                    .add_enabled(count > 0, egui::Button::new(label))
                    .clicked()
                {
                    self.apply_favorites(active, settings, add);
                }
            }
            self.tag_buttons(ui, active, settings, count);
        });
        self.show_tag_preview(ui.ctx(), active, settings);
    }

    fn apply_favorites(&mut self, active: &[usize], settings: &mut settings::Settings, add: bool) {
        for &i in active {
            let file = &mut self.files[i];
            if !file.marked {
                continue;
            }
            if add {
                settings.favorites.insert(file.path.clone());
            } else {
                settings.favorites.remove(&file.path);
            }
            file.marked = false;
        }
    }

    fn sort_files(&mut self) {
        let i = self.sort_column;
        if i == 0 {
            self.files.sort_by_cached_key(|f| f.name.to_lowercase());
            if self.descending {
                self.files.reverse();
            }
            return;
        }
        self.files.sort_by(|a, b| {
            let order = match i {
                1 => a.path.parent().cmp(&b.path.parent()),
                2 => a.path.extension().cmp(&b.path.extension()),
                3 => a.bytes.cmp(&b.bytes),
                _ => a.modified.cmp(&b.modified),
            };
            if self.descending {
                order.reverse()
            } else {
                order
            }
        });
    }
    fn store_filter(&mut self, settings: &mut settings::Settings) {
        let Some(root) = self.folder.clone() else {
            return;
        };
        let name = self.filter_name.trim().to_owned();
        if name.is_empty() {
            return;
        }
        let saved = LibraryFilter {
            root,
            name,
            query: self.filter.clone(),
            keywords: self.tag_filter.clone(),
            collection: self.collection.clone(),
            file_type: self.file_type.clone(),
            branch: self.branch.clone(),
            favorites_only: self.favorites_only,
        };
        if let Some(existing) = settings
            .library_filters
            .iter_mut()
            .find(|item| item.root == saved.root && item.name == saved.name)
        {
            *existing = saved;
        } else {
            settings.library_filters.push(saved);
        }
        self.filter_name.clear();
    }

    fn can_apply_filter(&self, item: &LibraryFilter) -> bool {
        self.folder.as_ref() == Some(&item.root)
            && item
                .branch
                .as_ref()
                .is_none_or(|dir| self.folders.contains_key(dir))
            && item
                .file_type
                .as_ref()
                .is_none_or(|ext| self.file_types.contains(ext))
    }

    fn apply_filter(&mut self, item: &LibraryFilter) {
        if !self.can_apply_filter(item) {
            return;
        }
        self.filter.clone_from(&item.query);
        self.tag_filter.clone_from(&item.keywords);
        self.collection.clone_from(&item.collection);
        self.file_type.clone_from(&item.file_type);
        self.branch.clone_from(&item.branch);
        self.favorites_only = item.favorites_only;
        self.filter_name.clone_from(&item.name);
        for file in &mut self.files {
            file.marked = false;
        }
    }

    fn saved_filters_menu(&mut self, ui: &mut egui::Ui, settings: &mut settings::Settings) {
        ui.menu_button("Filtros salvos", |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.filter_name)
                    .hint_text("Nome do filtro")
                    .desired_width(200.),
            );
            let name = self.filter_name.trim();
            let exists = settings
                .library_filters
                .iter()
                .any(|item| Some(&item.root) == self.folder.as_ref() && item.name == name);
            let label = if exists {
                "Atualizar filtro"
            } else {
                "Salvar filtro"
            };
            if ui
                .add_enabled(!name.is_empty(), egui::Button::new(label))
                .clicked()
            {
                self.store_filter(settings);
                ui.close_menu();
            }
            ui.separator();
            let mut remove = None;
            egui::ScrollArea::vertical()
                .max_height(250.)
                .show(ui, |ui| {
                    for (index, item) in settings.library_filters.iter().enumerate() {
                        if Some(&item.root) != self.folder.as_ref() {
                            continue;
                        }
                        ui.horizontal(|ui| {
                            if ui
                                .add_enabled(
                                    self.can_apply_filter(item),
                                    egui::Button::new(&item.name),
                                )
                                .on_disabled_hover_text("Subpasta ou tipo de arquivo indisponível")
                                .clicked()
                            {
                                self.apply_filter(item);
                                ui.close_menu();
                            }
                            if crate::shell::edit_sections::act(ui, "Remover")
                                .on_hover_text("Excluir apenas o filtro salvo")
                                .clicked()
                            {
                                remove = Some(index);
                            }
                        });
                    }
                    crate::theme::follow_focus(ui);
                });
            if let Some(index) = remove {
                settings.library_filters.remove(index);
            }
        });
    }

    fn tag_filter_menu(&mut self, ui: &mut egui::Ui, settings: &settings::Settings) {
        let label = match &self.tag_filter {
            TagFilter::All => "Palavras-chave".to_owned(),
            TagFilter::Untagged => "Sem palavras-chave".to_owned(),
            TagFilter::Selected { tags, any } => {
                let separator = if *any { " ou " } else { " e " };
                tags.iter().cloned().collect::<Vec<_>>().join(separator)
            }
        };
        egui::ComboBox::from_id_salt("library_keyword")
            .selected_text(label)
            .width(145.)
            .truncate()
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut self.tag_filter, TagFilter::All, "Sem filtro");
                ui.selectable_value(
                    &mut self.tag_filter,
                    TagFilter::Untagged,
                    "Sem palavras-chave",
                );
                let (mut selected, mut any) = match &self.tag_filter {
                    TagFilter::Selected { tags, any } => (tags.clone(), *any),
                    _ => (std::collections::BTreeSet::new(), false),
                };
                let mut options = std::collections::BTreeMap::new();
                for file in &self.files {
                    if let Some(raw) = settings.tags.get(&file.path) {
                        for tag in keywords(raw) {
                            options
                                .entry(tag.to_lowercase())
                                .or_insert_with(|| tag.to_owned());
                        }
                    }
                }
                // A tag removed during batch editing must remain available to uncheck.
                for tag in &selected {
                    options.entry(tag.clone()).or_insert_with(|| tag.clone());
                }
                if !selected.is_empty() {
                    ui.separator();
                    ui.radio_value(&mut any, false, "Todas as selecionadas");
                    ui.radio_value(&mut any, true, "Qualquer uma das selecionadas");
                }
                ui.separator();
                for (key, tag) in options {
                    let mut checked = selected.contains(&key);
                    if ui.check(&mut checked, tag).changed() {
                        if checked {
                            selected.insert(key);
                        } else {
                            selected.remove(&key);
                        }
                    }
                }
                if !selected.is_empty() {
                    self.tag_filter = TagFilter::Selected {
                        tags: selected,
                        any,
                    };
                } else if matches!(self.tag_filter, TagFilter::Selected { .. }) {
                    self.tag_filter = TagFilter::All;
                }
            });
    }

    fn filtered(&self, settings: &settings::Settings) -> Vec<usize> {
        let collection = self.current_collection(settings);
        let query = self.filter.to_lowercase();
        let terms: Vec<_> = query.split_whitespace().collect();
        self.files
            .iter()
            .enumerate()
            .filter(|(_, f)| {
                self.branch
                    .as_ref()
                    .is_none_or(|dir| f.path.starts_with(dir))
                    && self.file_type.as_ref().is_none_or(|ext| {
                        f.path
                            .extension()
                            .is_some_and(|actual| actual.eq_ignore_ascii_case(ext.as_str()))
                    })
                    && (self.collection.is_none()
                        || collection.is_some_and(|group| group.files.contains(&f.path)))
                    && (!self.favorites_only || settings.favorites.contains(&f.path))
                    && (self.tag_filter == TagFilter::All
                        || self
                            .tag_filter
                            .matches(settings.tags.get(&f.path).map_or("", String::as_str)))
                    && (terms.is_empty() || {
                        let relative = self
                            .folder
                            .as_ref()
                            .and_then(|root| f.path.strip_prefix(root).ok())
                            .unwrap_or(&f.path);
                        let path = relative.to_string_lossy().to_lowercase();
                        let tags = settings.tags.get(&f.path).map(|t| t.to_lowercase());
                        terms.iter().all(|term| {
                            path.contains(term) || tags.as_ref().is_some_and(|t| t.contains(term))
                        })
                    })
            })
            .map(|(i, _)| i)
            .collect()
    }
    fn create_subfolder(&mut self) -> Result<()> {
        let parent = self
            .branch
            .as_ref()
            .or(self.folder.as_ref())
            .context("Escolha uma pasta")?;
        let name = self.new_folder.trim();
        validate_library_name(name)?;
        let path = parent.join(name);
        fs::create_dir(&path)
            .with_context(|| format!("Não foi possível criar {}", path.display()))?;
        self.folders.insert(path.clone(), 0);
        self.branch = Some(path);
        self.new_folder.clear();
        self.favorites_only = false;
        self.filter.clear();
        Ok(())
    }

    pub fn list(&mut self, dir: PathBuf) -> Result<()> {
        let mut files = vec![];
        let mut folders = std::collections::BTreeMap::new();
        let mut file_types = std::collections::BTreeSet::new();
        let mut stack = vec![dir.clone()];
        while let Some(folder) = stack.pop() {
            let entries = match fs::read_dir(&folder) {
                Ok(v) => v,
                Err(e) if folder == dir => return Err(e.into()),
                Err(_) => continue,
            };
            for entry in entries.flatten() {
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                let path = entry.path();
                if kind.is_dir() {
                    folders.insert(path.clone(), 0);
                    stack.push(path);
                    continue;
                }
                if !kind.is_file() {
                    continue;
                }
                let ext = path
                    .extension()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_lowercase();
                if LIBRARY_EXTENSIONS.contains(&ext.as_str()) {
                    file_types.insert(ext.to_ascii_uppercase());
                    let meta = entry.metadata().ok();
                    files.push(Asset {
                        bytes: meta.as_ref().map_or(0, |m| m.len()),
                        modified: meta.and_then(|m| m.modified().ok()),
                        name: entry.file_name().to_string_lossy().to_string(),
                        path,
                        preview: None,
                        attempted: false,
                        marked: false,
                    })
                }
            }
        }

        if self.folder.as_ref() != Some(&dir)
            || self
                .file_type
                .as_ref()
                .is_some_and(|ext| !file_types.contains(ext))
        {
            self.file_type = None;
        }
        self.file_types = file_types;
        self.folders = folders;
        for asset in &files {
            for parent in asset
                .path
                .ancestors()
                .skip(1)
                .take_while(|p| p.starts_with(&dir))
            {
                *self.folders.entry(parent.to_owned()).or_default() += 1;
            }
        }
        if self.folder.as_ref() != Some(&dir) {
            self.tagging = false;
            self.batch_tags.clear();
            self.collection = None;
            self.collection_name.clear();
            self.collection_notice.clear();
            self.filter_name.clear();
            self.new_folder.clear();
            self.favorites_only = false;
            self.tag_filter = TagFilter::All;
            self.filter.clear();
        }
        if self
            .branch
            .as_ref()
            .is_some_and(|p| !self.folders.contains_key(p))
        {
            self.branch = None;
        }
        self.folder = Some(dir);
        self.pending_tags = None;
        self.files = files;
        self.sort_files();

        Ok(())
    }
}
fn has_companion(path: &std::path::Path) -> Result<bool> {
    for aux in companion_paths(path) {
        if aux.try_exists()? {
            return Ok(true);
        }
    }
    Ok(false)
}
fn copy_library_asset(old: &std::path::Path, new: &std::path::Path) -> Result<fs::Metadata> {
    let parent = new.parent().context("Pasta inválida")?;
    let studio = old
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("studio3"));
    ensure!(!new.try_exists()?, "Arquivo já existe");
    ensure!(!(studio && has_companion(new)?), "Auxiliar já existe");
    let stage = |src: &std::path::Path| -> Result<tempfile::NamedTempFile> {
        ensure!(src.symlink_metadata()?.is_file(), "Arquivo inválido");
        let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
        std::io::copy(&mut fs::File::open(src)?, &mut tmp)?;
        Ok(tmp)
    };
    let main = stage(old)?;
    let meta = main.as_file().metadata()?;
    let mut staged = Vec::new();
    if studio {
        for (src, dst) in companion_paths(old).iter().zip(companion_paths(new)) {
            if src.try_exists()? {
                staged.push((stage(src)?, dst));
            }
        }
    }
    staged.push((main, new.to_owned()));
    let mut done: Vec<PathBuf> = Vec::new();
    for (file, dst) in staged {
        if let Err(error) = file.persist_noclobber(&dst) {
            for aux in done {
                fs::remove_file(&aux).with_context(|| {
                    format!("Falha ao remover auxiliar da cópia: {}", aux.display())
                })?;
            }
            return Err(error.into());
        }
        done.push(dst);
    }
    Ok(meta)
}

fn move_library_item(old: &std::path::Path, new: &std::path::Path) -> Result<()> {
    // MoveFileW fails if another program creates the destination after our check.
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn MoveFileW(old: *const u16, new: *const u16) -> i32;
        }
        let wide = |p: &std::path::Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
        let (src, dst) = (wide(old), wide(new));
        // SAFETY: both buffers are NUL terminated and live through the call.
        if unsafe { MoveFileW(src.as_ptr(), dst.as_ptr()) } == 0 {
            return Err(std::io::Error::last_os_error())
                .context("Não foi possível renomear o item");
        }
    }
    #[cfg(not(windows))]
    fs::rename(old, new).context("Não foi possível renomear o item")?;
    Ok(())
}
fn validate_library_name(name: &str) -> Result<()> {
    ensure!(
        !name.is_empty()
            && !name.ends_with('.')
            && !name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
            && !name.chars().any(char::is_control),
        "Nome inválido"
    );
    Ok(())
}
pub(super) fn thumbnail(ctx: &egui::Context, path: &std::path::Path) -> Result<TextureHandle> {
    ensure!(path.metadata()?.len() < 48_000_000, "Arquivo grande");
    let ext = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    let data = fs::read(path)?;
    let pixels = match ext.as_str() {
        "studio3" => {
            let s = images::studio_preview(&data, 100.)?;
            images::decode(s.raster.as_ref().unwrap())?.into()
        }
        ext if output::is_project(ext) => {
            let d: Doc = serde_json::from_slice(&data)?;
            d.validate()?;
            let dpi = (160. * 25.4 / d.size[0].max(d.size[1])).ceil() as u32;
            image::load_from_memory(&output::encode(&d, "png", dpi)?)?
        }
        "svg" => {
            let tree = resvg::usvg::Tree::from_data(&data, &Default::default())?;
            let scale = 150. / tree.size().width().max(tree.size().height());
            let mut p = resvg::tiny_skia::Pixmap::new(
                (scale * tree.size().width()).ceil() as u32,
                (scale * tree.size().height()).ceil() as u32,
            )
            .context("Dimensões inválidas")?;
            resvg::render(
                &tree,
                resvg::tiny_skia::Transform::from_scale(scale, scale),
                &mut p.as_mut(),
            );
            image::load_from_memory(&p.encode_png()?)?
        }
        _ => image::load_from_memory(&data)?,
    };
    let image = pixels.thumbnail(150, 150).into_rgba8();
    let preview = egui::ColorImage::from_rgba_unmultiplied(
        [image.width() as usize, image.height() as usize],
        image.as_raw(),
    );
    Ok(ctx.load_texture("prévia", preview, egui::TextureOptions::LINEAR))
}
#[cfg(test)]
mod checks {
    use super::*;
    #[test]
    fn import_library_copies_without_overwriting() -> Result<()> {
        for which in 0..3 {
            let companion_path = |path: &std::path::Path| companion_paths(path)[which].clone();
            let src = tempfile::tempdir()?;
            let root = tempfile::tempdir()?;
            let dir = root.path().join("Projetos");
            fs::create_dir(&dir)?;
            let old = src.path().join("Flor.studio3");
            let new = dir.join("Flor.studio3");
            let svg = src.path().join("A.svg");
            fs::write(&old, "arte")?;
            fs::write(companion_path(&old), "dados")?;
            fs::write(&svg, "novo")?;
            fs::write(dir.join("A.svg"), "original")?;
            let mut app = App::default();
            app.workspace.list(root.path().to_owned())?;
            app.workspace.branch = Some(dir.clone());
            assert!(app.import_library_files(vec![svg, old.clone()]).is_err());
            assert_eq!(fs::read_to_string(dir.join("A.svg"))?, "original");
            assert_eq!(fs::read_to_string(&new)?, "arte");
            assert_eq!(fs::read_to_string(companion_path(&new))?, "dados");
            assert_eq!(fs::read_to_string(&old)?, "arte");
            assert_eq!(fs::read_to_string(companion_path(&old))?, "dados");
            assert!(app.workspace.files.iter().any(|f| f.path == new));
            fs::remove_file(&new)?;
            fs::write(companion_path(&new), "preservar")?;
            assert!(app.import_library_files(vec![old]).is_err());
            assert!(!new.exists());
            assert_eq!(fs::read_to_string(companion_path(&new))?, "preservar");
        }
        Ok(())
    }

    #[test]
    fn duplicate_studio_pair() -> Result<()> {
        for which in 0..3 {
            let companion_path = |path: &std::path::Path| companion_paths(path)[which].clone();
            let temp = tempfile::tempdir()?;
            let root = temp.path();
            let old = root.join("Flor.studio3");
            let occupied = root.join("Flor - Cópia.studio3");
            let orphan = companion_path(&root.join("Flor - Cópia (2).studio3"));
            let new = root.join("Flor - Cópia (3).studio3");
            fs::write(&old, "arte")?;
            fs::write(companion_path(&old), "dados")?;
            fs::write(&occupied, "outra")?;
            fs::write(&orphan, "outros")?;
            let mut app = App::default();
            app.workspace.list(root.to_owned())?;
            app.settings.tags.insert(old.clone(), "Rosa".into());
            app.settings.favorites.insert(old.clone());
            app.duplicate_library_file(old.clone())?;
            assert_eq!(fs::read_to_string(&old)?, "arte");
            assert_eq!(fs::read_to_string(companion_path(&old))?, "dados");
            assert_eq!(fs::read_to_string(&occupied)?, "outra");
            assert_eq!(fs::read_to_string(&orphan)?, "outros");
            assert_eq!(fs::read_to_string(&new)?, "arte");
            assert_eq!(fs::read_to_string(companion_path(&new))?, "dados");
            assert_eq!(app.settings.tags[&new], "Rosa");
            assert!(app.settings.favorites.contains(&old));
            assert!(!app.settings.favorites.contains(&new));
            assert_eq!(app.workspace.folders[root], 3);
            assert_eq!(app.workspace.files.len(), 3);
        }
        Ok(())
    }

    #[test]
    fn move_studio_pair() -> Result<()> {
        for which in 0..3 {
            let companion_path = |path: &std::path::Path| companion_paths(path)[which].clone();
            let temp = tempfile::tempdir()?;
            let root = temp.path().join("Artes");
            let src = root.join("A");
            let dst = root.join("B");
            fs::create_dir_all(&src)?;
            fs::create_dir_all(&dst)?;
            let old = src.join("Flor.studio3");
            let new = dst.join("Flor.studio3");
            fs::write(&old, "arte")?;
            fs::write(companion_path(&old), "dados")?;
            let mut app = App::default();
            app.workspace.list(root.clone())?;
            app.settings.tags.insert(old.clone(), "Rosa".into());
            app.settings.favorites.insert(old.clone());
            assert!(
                app.move_library_file(old.clone(), temp.path().to_owned())
                    .is_err()
            );
            fs::write(&new, "outra")?;
            assert!(app.move_library_file(old.clone(), dst.clone()).is_err());
            assert_eq!(fs::read_to_string(&new)?, "outra");
            fs::remove_file(&new)?;
            fs::write(companion_path(&new), "outros")?;
            assert!(app.move_library_file(old.clone(), dst.clone()).is_err());
            assert_eq!(fs::read_to_string(companion_path(&new))?, "outros");
            fs::remove_file(companion_path(&new))?;
            app.move_library_file(old.clone(), dst.clone())?;
            assert!(!old.exists() && !companion_path(&old).exists());
            assert_eq!(fs::read_to_string(&new)?, "arte");
            assert_eq!(fs::read_to_string(companion_path(&new))?, "dados");
            assert_eq!(app.workspace.folders[&src], 0);
            assert_eq!(app.workspace.folders[&dst], 1);
            assert_eq!(app.workspace.folders[&root], 1);
            assert!(app.settings.favorites.contains(&new));
            assert_eq!(app.settings.tags[&new], "Rosa");
        }
        Ok(())
    }

    #[test]
    fn rename_studio_pair() -> Result<()> {
        for which in 0..3 {
            let companion_path = |path: &std::path::Path| companion_paths(path)[which].clone();
            let temp = tempfile::tempdir()?;
            let old = temp.path().join("Arte.STUDIO3");
            let new = temp.path().join("Flor.STUDIO3");
            let src = companion_path(&old);
            let dst = companion_path(&new);
            fs::write(&old, "arte")?;
            fs::write(&dst, "outra")?;
            let mut app = App::default();
            app.workspace.list(temp.path().to_owned())?;
            app.settings.favorites.insert(old.clone());
            assert!(app.rename_library_file(old.clone(), "Flor").is_err());
            fs::write(&src, "dados")?;
            assert!(app.rename_library_file(old.clone(), "Flor").is_err());
            assert_eq!(fs::read_to_string(&dst)?, "outra");
            fs::remove_file(&dst)?;
            #[cfg(windows)]
            {
                use std::os::windows::fs::OpenOptionsExt;
                let _lock = fs::OpenOptions::new().read(true).share_mode(1).open(&old)?;
                assert!(app.rename_library_file(old.clone(), "Flor").is_err());
                assert_eq!(fs::read_to_string(&src)?, "dados");
                assert!(!dst.exists() && !new.exists());
                assert!(app.settings.favorites.contains(&old));
            }
            app.rename_library_file(old.clone(), "Flor")?;
            assert!(!old.exists() && !src.exists());
            assert_eq!(fs::read_to_string(&dst)?, "dados");
            assert_eq!(fs::read_to_string(&new)?, "arte");
            assert!(app.settings.favorites.contains(&new));
        }
        Ok(())
    }

    #[test]
    fn rename_library_asset() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let old = temp.path().join("Arte.SVG");
        let taken = temp.path().join("Outra.SVG");
        let new = temp.path().join("Flor.01.SVG");
        fs::write(&old, "original")?;
        fs::write(&taken, "outra")?;
        let mut app = App::default();
        app.workspace.list(temp.path().to_owned())?;
        app.settings.favorites.insert(old.clone());
        app.settings.tags.insert(old.clone(), "flores".into());
        app.settings.recent.push(old.clone());
        app.file = Some(old.clone());
        app.workspace.tabs.push(Tab {
            file: Some(old.clone()),
            ..Default::default()
        });
        for stem in ["Outra", "../Fora", ""] {
            assert!(app.rename_library_file(old.clone(), stem).is_err());
            assert_eq!(fs::read_to_string(&taken)?, "outra");
            assert!(app.settings.favorites.contains(&old));
        }
        app.rename_library_file(old.clone(), "Flor.01")?;
        assert!(!old.exists());
        assert_eq!(fs::read_to_string(&new)?, "original");
        assert!(app.settings.favorites.contains(&new));
        assert_eq!(app.settings.tags[&new], "flores");
        assert_eq!(app.settings.recent.last(), Some(&new));
        assert_eq!(app.workspace.tabs.last().unwrap().file.as_ref(), Some(&new));
        assert_eq!(app.workspace.files[0].name, "Flor.01.SVG");
        assert_eq!(app.file, Some(new));
        Ok(())
    }

    #[test]
    fn rename_library_subtree() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let old = temp.path().join("Artes");
        let new = temp.path().join("Flores");
        let file = old.join("A").join("flor.svg");
        fs::create_dir_all(old.join("A"))?;
        fs::create_dir(temp.path().join("Outra"))?;
        fs::write(&file, "<svg/>")?;
        let mut app = App::default();
        app.workspace.list(temp.path().to_owned())?;
        app.workspace.branch = Some(old.clone());
        app.settings.tags.insert(file.clone(), "Rosa".into());
        app.settings.favorites.insert(file.clone());
        app.settings.library_roots.insert(old.clone());
        app.settings.recent.push(file.clone());
        app.file = Some(file.clone());
        for bad in ["Outra", "../Fora", ""] {
            app.workspace.rename_folder = bad.into();
            assert!(app.rename_library_folder().is_err());
            assert!(file.exists() && app.settings.favorites.contains(&file));
        }
        app.workspace.rename_folder = "Flores".into();
        app.rename_library_folder()?;
        let moved = new.join("A").join("flor.svg");
        assert!(moved.exists() && !old.exists());
        assert!(app.settings.library_roots.contains(&new));
        assert!(app.settings.favorites.contains(&moved));
        assert_eq!(app.settings.tags[&moved], "Rosa");
        assert_eq!(app.workspace.files[0].path, moved);
        assert_eq!(app.workspace.folders[&new], 1);
        assert_eq!(app.settings.recent.last(), Some(&moved));
        assert_eq!(app.file, Some(moved));
        Ok(())
    }

    #[test]
    fn create_nested_folders() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let mut w = Workspace::default();
        w.list(temp.path().to_owned())?;
        for name in ["", ".", "..", "../escape", "a/b", r"a\b", "C:foo", "nome."] {
            w.new_folder = name.into();
            assert!(w.create_subfolder().is_err());
        }
        for name in ["Artes", "Flores"] {
            w.new_folder = name.into();
            w.create_subfolder()?;
        }
        let path = temp.path().join("Artes").join("Flores");
        assert!(path.is_dir());
        w.list(temp.path().to_owned())?;
        assert_eq!(w.branch.as_ref(), Some(&path));
        assert_eq!(w.folders[&path], 0);
        w.branch = None;
        w.new_folder = "Artes".into();
        assert!(w.create_subfolder().is_err());
        assert!(path.is_dir());
        Ok(())
    }

    #[test]
    fn folder_keywords() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let dir = temp.path().join("Cards");
        fs::create_dir_all(dir.join("A"))?;
        let path = dir.join("A/rose.svg");
        fs::write(&path, "<svg/>")?;
        fs::write(temp.path().join("rose.svg"), "<svg/>")?;
        let mut a = App::default();
        let w = &mut a.workspace;
        w.list(temp.path().to_owned())?;
        assert_eq!(w.folders[&dir], 1);
        w.branch = Some(dir);
        assert_eq!(w.filtered(&a.settings).len(), 1);
        a.settings.tags.insert(path.clone(), "Flor".into());
        w.branch = None;
        w.filter = "  cARDS   ROSE flor  ".into();
        assert_eq!(w.filtered(&a.settings).len(), 1);
        w.filter = "Cards rose azul".into();
        assert!(w.filtered(&a.settings).is_empty());
        w.filter = "FLOR".into();
        assert_eq!(w.files[w.filtered(&a.settings)[0]].path, path);
        w.favorites_only = true;
        assert!(w.filtered(&a.settings).is_empty());
        a.settings.favorites.insert(path);
        assert_eq!(w.filtered(&a.settings).len(), 1);
        Ok(())
    }
    #[test]
    fn batch_favorites_only_marked_results() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        for name in ["A.svg", "B.svg", "C.svg", "D.png"] {
            fs::write(root.join(name), "arte")?;
        }
        let mut app = App::default();
        let w = &mut app.workspace;
        w.list(root.to_owned())?;
        w.file_type = Some("SVG".into());
        for file in &mut w.files {
            file.marked = file.name != "C.svg";
        }
        let active = w.filtered(&app.settings);
        w.apply_favorites(&active, &mut app.settings, true);
        assert_eq!(app.settings.favorites.len(), 2);
        assert!(app.settings.favorites.contains(&root.join("A.svg")));
        assert!(app.settings.favorites.contains(&root.join("B.svg")));
        assert!(active.iter().all(|&i| !w.files[i].marked));

        app.settings.favorites.insert(root.join("D.png"));
        w.favorites_only = true;
        for file in &mut w.files {
            file.marked = file.name != "B.svg";
        }
        let active = w.filtered(&app.settings);
        w.apply_favorites(&active, &mut app.settings, false);
        assert_eq!(app.settings.favorites.len(), 2);
        assert!(app.settings.favorites.contains(&root.join("B.svg")));
        assert!(app.settings.favorites.contains(&root.join("D.png")));
        assert_eq!(w.filtered(&app.settings).len(), 1);
        Ok(())
    }

    #[test]
    fn batch_remove_exact_tags() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let mut app = App::default();
        for (name, tags) in [
            ("A.svg", "Rosa, Rosa clara, Férias, Azul"),
            ("B.svg", "ROSA"),
            ("C.svg", "Rosa"),
            ("D.png", "Rosa"),
        ] {
            fs::write(root.join(name), "arte")?;
            app.settings.tags.insert(root.join(name), tags.into());
        }
        let w = &mut app.workspace;
        w.list(root.to_owned())?;
        w.file_type = Some("SVG".into());
        for file in &mut w.files {
            file.marked = file.name != "C.svg";
        }
        w.batch_tags = " rosa, , FÉRIAS ".into();
        let active = w.filtered(&app.settings);
        w.pending_tags = Some(w.tag_preview(&active, &app.settings, tags::TagAction::Remove));
        w.confirm_tags(&active, &mut app.settings);
        assert_eq!(app.settings.tags[&root.join("A.svg")], "Rosa clara, Azul");
        assert!(!app.settings.tags.contains_key(&root.join("B.svg")));
        assert_eq!(app.settings.tags[&root.join("C.svg")], "Rosa");
        assert_eq!(app.settings.tags[&root.join("D.png")], "Rosa");
        assert!(active.iter().all(|&i| !w.files[i].marked));
        assert!(w.batch_tags.is_empty());
        Ok(())
    }

    #[test]
    fn batch_tags_only_marked_results() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        for name in ["A.svg", "B.svg", "C.svg", "D.png"] {
            fs::write(root.join(name), "arte")?;
        }
        let mut app = App::default();
        let w = &mut app.workspace;
        w.list(root.to_owned())?;
        w.file_type = Some("SVG".into());
        for file in &mut w.files {
            file.marked = file.name != "C.svg";
        }
        app.settings
            .tags
            .insert(root.join("A.svg"), "Férias, ROSA".into());
        w.descending = true;
        w.sort_files();
        w.batch_tags = " rosa, Flor azul, , FLOR AZUL ".into();
        let active = w.filtered(&app.settings);
        w.pending_tags = Some(w.tag_preview(&active, &app.settings, tags::TagAction::Add));
        w.confirm_tags(&active, &mut app.settings);
        assert_eq!(
            app.settings.tags[&root.join("A.svg")],
            "Férias, ROSA, Flor azul"
        );
        assert_eq!(app.settings.tags[&root.join("B.svg")], "rosa, Flor azul");
        assert!(!app.settings.tags.contains_key(&root.join("C.svg")));
        assert!(!app.settings.tags.contains_key(&root.join("D.png")));
        assert!(active.iter().all(|&i| !w.files[i].marked));
        assert!(w.batch_tags.is_empty());
        Ok(())
    }

    #[test]
    fn multiple_keywords_match_exact_terms() {
        let mut filter = TagFilter::Selected {
            tags: ["rosa".into(), "férias".into()].into(),
            any: false,
        };
        assert!(filter.matches(" FÉRIAS, Rosa, outras "));
        assert!(!filter.matches("Rosa clara, férias"));
        assert!(!filter.matches("Rosa, rosa"));
        if let TagFilter::Selected { any, .. } = &mut filter {
            *any = true;
        }
        assert!(filter.matches("Rosa clara, férias"));
        assert!(filter.matches("ROSA"));
        assert!(!filter.matches("Rosa clara"));
        assert!(!filter.matches(" , "));
    }

    #[test]
    fn saved_library_filters_roundtrip() -> Result<()> {
        let mut settings: settings::Settings = serde_json::from_str(r#"{"tags":{}}"#)?;
        assert!(settings.library_filters.is_empty());
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let dir = root.join("Flores");
        fs::create_dir(&dir)?;
        let file = dir.join("rosa.svg");
        fs::write(&file, "arte")?;
        settings.favorites.insert(file.clone());
        settings.tags.insert(file, "VERÃO, jardim".into());
        let mut w = Workspace::default();
        w.list(root.to_owned())?;
        w.filter_name = " Flores ".into();
        w.store_filter(&mut settings);
        w.filter_name = "Flores".into();
        w.filter = "rosa".into();
        w.file_type = Some("SVG".into());
        w.branch = Some(dir.clone());
        w.favorites_only = true;
        w.tag_filter = TagFilter::Selected {
            tags: ["verão".into(), "jardim".into()].into(),
            any: false,
        };
        w.store_filter(&mut settings);
        let restored: settings::Settings = serde_json::from_slice(&serde_json::to_vec(&settings)?)?;
        assert_eq!(restored.library_filters.len(), 1);
        let item = &restored.library_filters[0];
        let mut fresh = Workspace::default();
        fresh.list(dir.clone())?;
        assert!(!fresh.can_apply_filter(item));
        fresh.list(root.to_owned())?;
        fresh.apply_filter(item);
        assert_eq!(fresh.branch, Some(dir));
        assert_eq!(fresh.filter, "rosa");
        assert_eq!(fresh.file_type, w.file_type);
        assert!(fresh.favorites_only && fresh.tag_filter == w.tag_filter);
        assert_eq!(fresh.filtered(&restored).len(), 1);
        fresh.folders.clear();
        assert!(!fresh.can_apply_filter(item));
        Ok(())
    }

    #[test]
    fn exact_keyword_filter() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let mut app = App::default();
        let w = &mut app.workspace;
        for (name, tags) in [
            ("A.svg", "Rosa clara, FÉRIAS"),
            ("B.png", "rosa, férias"),
            ("Rosa.svg", " , "),
        ] {
            let path = root.join(name);
            fs::write(&path, "arte")?;
            app.settings.tags.insert(path, tags.into());
        }
        w.list(root.to_owned())?;
        w.tag_filter = TagFilter::Selected {
            tags: ["rosa".into()].into(),
            any: false,
        };
        let active = w.filtered(&app.settings);
        assert_eq!(active.len(), 1);
        assert_eq!(w.files[active[0]].path, root.join("B.png"));
        w.tag_filter = TagFilter::Selected {
            tags: ["férias".into()].into(),
            any: false,
        };
        assert_eq!(w.filtered(&app.settings).len(), 2);
        w.file_type = Some("SVG".into());
        assert_eq!(w.filtered(&app.settings).len(), 1);
        w.favorites_only = true;
        assert!(w.filtered(&app.settings).is_empty());
        app.settings.favorites.insert(root.join("A.svg"));
        assert_eq!(w.filtered(&app.settings).len(), 1);
        Ok(())
    }

    #[test]
    fn untagged_filter_tracks_edits_and_resets_on_root_change() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let other = tempfile::tempdir()?;
        let mut app = App::default();
        let w = &mut app.workspace;
        let file = root.join("A.svg");
        fs::write(&file, "arte")?;
        w.list(root.to_owned())?;
        w.tag_filter = TagFilter::Untagged;
        assert_eq!(w.filtered(&app.settings).len(), 1);
        app.settings.tags.insert(file.clone(), " , , ".into());
        assert_eq!(w.filtered(&app.settings).len(), 1);
        app.settings.tags.insert(file, "Flor".into());
        w.list(root.to_owned())?;
        assert!(w.filtered(&app.settings).is_empty());
        w.list(other.path().to_owned())?;
        assert!(w.tag_filter == TagFilter::All);
        Ok(())
    }

    #[test]
    fn library_type_filter() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let dir = root.join("Cartões");
        fs::create_dir(&dir)?;
        let svg = dir.join("flor.SvG");
        let png = dir.join("flor.png");
        let other = root.join("flor.svg");
        for path in [&svg, &png, &other] {
            fs::write(path, "arte")?;
        }
        let mut app = App::default();
        let w = &mut app.workspace;
        w.list(root.to_owned())?;
        assert_eq!(w.file_types.len(), 2);
        w.file_type = Some("SVG".into());
        assert_eq!(w.filtered(&app.settings).len(), 2);
        w.branch = Some(dir);
        w.filter = "flor".into();
        w.favorites_only = true;
        app.settings.favorites.insert(png);
        assert!(w.filtered(&app.settings).is_empty());
        app.settings.favorites.insert(svg.clone());
        w.list(root.to_owned())?;
        assert_eq!(w.file_type.as_deref(), Some("SVG"));
        assert_eq!(w.filtered(&app.settings).len(), 1);
        fs::remove_file(svg)?;
        fs::remove_file(other)?;
        w.list(root.to_owned())?;
        assert_eq!(w.file_type, None);
        assert_eq!(w.filtered(&app.settings).len(), 1);
        Ok(())
    }

    #[test]
    fn icon_sort_survives_refresh() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        fs::write(root.join("B.svg"), "1234")?;
        fs::write(root.join("A.svg"), "1")?;
        let mut w = Workspace::default();
        w.list(root.to_owned())?;
        assert_eq!(w.files[0].name, "A.svg");
        w.sort_column = 3;
        w.descending = true;
        w.sort_files();
        assert_eq!(w.files[0].name, "B.svg");
        fs::write(root.join("C.svg"), "12")?;
        w.list_view = true;
        w.list(root.to_owned())?;
        assert_eq!(
            w.files.iter().map(|f| f.bytes).collect::<Vec<_>>(),
            [4, 2, 1]
        );
        w.list_view = false;
        w.descending = false;
        w.sort_files();
        assert_eq!(
            w.files.iter().map(|f| f.bytes).collect::<Vec<_>>(),
            [1, 2, 4]
        );
        Ok(())
    }

    #[test]
    fn list_and_search() -> Result<()> {
        let temp = tempfile::tempdir()?;
        fs::write(temp.path().join("flor.svg"), "<svg/>")?;
        let mut app = App::default();
        app.workspace.list(temp.path().to_path_buf())?;
        app.workspace.library = true;
        app.workspace.list_view = true;
        app.workspace.filter = "FLOR".into();
        assert_eq!(app.workspace.files[0].bytes, 6);
        let ctx = egui::Context::default();
        crate::ui::style(&ctx);
        let out = ctx.run(egui::RawInput::default(), |ctx| app.render(ctx));
        assert!(!out.shapes.is_empty());
        Ok(())
    }
}
