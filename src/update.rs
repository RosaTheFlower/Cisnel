// SPDX-License-Identifier: GPL-3.0-or-later
//! Atualização: procura uma versão nova na página de versões do projeto, baixa, confere e
//! troca o programa ao fechar. Quem conversa com a internet é o `curl` que já vem no
//! Windows. Nada do que a pessoa faz no programa é enviado.
use super::*;
use crate::shell::edit_sections::{act, title};
use crate::ui::{note, primary};
use egui::{RichText, Ui, vec2};
use serde_json::Value;
use std::path::Path as File;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

type Version = [u32; 3];
/// Nomes dos arquivos na página de versões.
const EXE: &str = "Cisnel.exe";
const FULL: &str = "Cisnel-completo.exe";
/// Fim do nome do programa antigo, apagado na abertura seguinte.
const OLD: &str = ".antigo";
/// Maior arquivo aceito.
const MOST: u64 = 1_500_000_000;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Release {
    version: Version,
    notes: String,
    url: String,
    size: u64,
    /// SHA-256 informado pela página, conferido depois de baixar.
    sha: String,
    /// A cópia em uso traz conversores que a nova não tem.
    smaller: bool,
}
/// Resposta da linha que procura ou baixa.
enum News {
    Found(Result<Option<Release>>),
    Loaded(Result<PathBuf>),
}
#[derive(Default)]
enum Stage {
    #[default]
    Quiet,
    Looking,
    Offer(Release),
    Loading(Release),
    /// Baixado e conferido, à espera de o programa fechar.
    Ready(Release, PathBuf),
}
#[derive(Default)]
pub(crate) struct Update {
    stage: Stage,
    news: Option<Receiver<News>>,
    /// A pessoa pediu a procura, e quer saber também quando não há nada.
    asked: bool,
    pub open: bool,
    answer: String,
    stop: Arc<AtomicBool>,
    /// Arquivo que está chegando, para medir o andamento.
    part: PathBuf,
}
impl Drop for Update {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn version(text: &str) -> Option<Version> {
    let mut parts = text.trim().trim_start_matches(['v', 'V']).split('.');
    let mut next = || parts.next()?.parse().ok();
    let v = [next()?, next()?, next()?];
    parts.next().is_none().then_some(v)
}
fn dotted(v: Version) -> String {
    v.map(|n| n.to_string()).join(".")
}
fn current() -> Version {
    version(env!("CARGO_PKG_VERSION")).unwrap_or_default()
}
/// `dono/projeto` do endereço do código. Uma cópia mudada, com o código em outro lugar,
/// procura as versões dela.
fn project(source: &str) -> Option<&str> {
    let name = source.trim_end_matches('/');
    let name = name.strip_prefix("https://github.com/")?;
    let fine = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/');
    (name.split('/').count() == 2 && name.chars().all(fine)).then_some(name)
}
/// Lê a resposta da página. `None` quando a versão publicada não é mais nova.
fn release(json: &[u8], project: &str, now: Version, full: bool) -> Result<Option<Release>> {
    let page: Value = serde_json::from_slice(json).context("Resposta que não deu para ler")?;
    let tag = page["tag_name"].as_str().unwrap_or_default();
    let found = version(tag).with_context(|| format!("Número de versão desconhecido: {tag}"))?;
    if found <= now {
        return Ok(None);
    }
    let files = page["assets"].as_array().map_or(&[][..], Vec::as_slice);
    let named = |name: &str| files.iter().find(|f| f["name"].as_str() == Some(name));
    let same = if full { named(FULL) } else { None };
    let file = same
        .or_else(|| named(EXE))
        .with_context(|| format!("A versão {} não traz o {EXE}", dotted(found)))?;
    let url = file["browser_download_url"].as_str().unwrap_or_default();
    let home = format!("https://github.com/{project}/releases/download/");
    // O teste das telas baixa de um servidor local.
    let local = cfg!(feature = "ui-preview") && url.starts_with("http://127.0.0.1:");
    ensure!(
        local || url.starts_with(&home),
        "O arquivo não está na página do Cisnel"
    );
    let size = file["size"].as_u64().unwrap_or(0);
    ensure!((1..=MOST).contains(&size), "Tamanho de arquivo inesperado");
    let sha = file["digest"]
        .as_str()
        .and_then(|d| d.strip_prefix("sha256:"));
    let sha = sha.filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()));
    Ok(Some(Release {
        version: found,
        notes: page["body"]
            .as_str()
            .unwrap_or_default()
            .chars()
            .take(6000)
            .collect(),
        url: url.into(),
        size,
        sha: sha
            .context("A página não informa a conferência do arquivo")?
            .to_ascii_lowercase(),
        smaller: full && same.is_none(),
    }))
}
/// O `curl` do Windows, pelo caminho inteiro, para não rodar outro de mesmo nome.
#[cfg(windows)]
fn curl() -> Command {
    use std::os::windows::process::CommandExt;
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let mut cmd = Command::new(PathBuf::from(root).join("System32").join("curl.exe"));
    cmd.creation_flags(0x08000000);
    cmd
}
#[cfg(not(windows))]
fn curl() -> Command {
    Command::new("curl")
}
fn reason(code: Option<i32>) -> &'static str {
    match code {
        Some(5..=7 | 28 | 52 | 55 | 56) => "Sem resposta. Confira a conexão com a internet",
        Some(35 | 51 | 58 | 60 | 77 | 83) => "A conexão segura falhou",
        Some(23) => "Não deu para gravar o arquivo. Confira o espaço em disco",
        Some(63) => "O arquivo é maior que o esperado",
        _ => "A internet respondeu com erro",
    }
}
/// Pedidos só por HTTPS, também depois de um desvio. O teste usa um servidor local.
fn request(url: &str) -> Command {
    let mut cmd = curl();
    // Sem o arquivo de ajustes do curl que a pessoa possa ter.
    cmd.arg("--disable");
    if !cfg!(any(test, feature = "ui-preview")) {
        cmd.args(["--proto", "=https", "--proto-redir", "=https"]);
    }
    cmd.args(["--silent", "--location", "--max-redirs", "5"])
        .args(["--connect-timeout", "15", "--user-agent", "Cisnel"])
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    cmd.arg("--url").arg(url);
    cmd
}
fn look(url: &str, project: &str, now: Version, full: bool) -> Result<Option<Release>> {
    let out = request(url)
        .args(["--max-time", "30", "--max-filesize", "4000000"])
        .args(["--header", "Accept: application/vnd.github+json"])
        .args(["--write-out", "\n%{http_code}"])
        .output()
        .context("O curl do Windows não foi encontrado")?;
    ensure!(out.status.success(), "{}", reason(out.status.code()));
    let cut = out.stdout.iter().rposition(|b| *b == b'\n').unwrap_or(0);
    let (body, code) = out.stdout.split_at(cut);
    match std::str::from_utf8(code).unwrap_or_default().trim() {
        "200" => release(body, project, now, full),
        "404" => anyhow::bail!("Ainda não há versão publicada para baixar"),
        "403" | "429" => anyhow::bail!("Muitas consultas seguidas. Tente daqui a uma hora"),
        code => anyhow::bail!("A página respondeu com o erro {code}"),
    }
}
/// Baixa para `part`, na pasta do programa, e confere tamanho e SHA-256.
fn load(new: &Release, part: &File, stop: &AtomicBool) -> Result<PathBuf> {
    let clean = |e: anyhow::Error| {
        let _ = fs::remove_file(part);
        e
    };
    let run = || -> Result<PathBuf> {
        fs::File::create(part).with_context(|| {
            "O Windows não deixa gravar na pasta do programa. Mova o Cisnel.exe para uma pasta sua, como Documentos, e tente de novo"
        })?;
        let mut child = request(&new.url)
            .args(["--fail", "--max-filesize", &new.size.to_string()])
            .args(["--speed-limit", "200", "--speed-time", "60", "--output"])
            .arg(part)
            .stdout(Stdio::null())
            .spawn()
            .context("O curl do Windows não foi encontrado")?;
        let status = loop {
            if let Some(status) = child.try_wait()? {
                break status;
            }
            if stop.load(Ordering::Relaxed) {
                let _ = child.kill();
                let _ = child.wait();
                anyhow::bail!("Cancelado");
            }
            std::thread::sleep(Duration::from_millis(60));
        };
        ensure!(status.success(), "{}", reason(status.code()));
        check(part, new)?;
        Ok(part.to_owned())
    };
    run().map_err(clean)
}
fn check(file: &File, new: &Release) -> Result<()> {
    let mut input = std::io::BufReader::with_capacity(1 << 20, fs::File::open(file)?);
    let mut sum = Sha256::default();
    let mut size = 0;
    let mut block = vec![0; 1 << 20];
    loop {
        let n = std::io::Read::read(&mut input, &mut block)?;
        if n == 0 {
            break;
        }
        if size == 0 && cfg!(windows) {
            ensure!(
                block.starts_with(b"MZ"),
                "O arquivo baixado não é um programa"
            );
        }
        size += n as u64;
        sum.add(&block[..n]);
    }
    ensure!(
        size == new.size && sum.hex() == new.sha,
        "O arquivo chegou diferente do publicado e foi descartado. Tente de novo"
    );
    Ok(())
}
/// Põe `new` no lugar de `exe`. Um programa aberto pode mudar de nome, mas não ser apagado,
/// então o antigo sai da frente e some na abertura seguinte.
fn swap(exe: &File, new: &File) -> Result<()> {
    let old = aside(exe);
    if old.exists() {
        fs::remove_file(&old).context("A versão antiga ainda está em uso")?;
    }
    fs::rename(exe, &old).context("O programa não pôde ser trocado")?;
    if let Err(e) = fs::rename(new, exe) {
        fs::rename(&old, exe).context("A versão anterior ficou com outro nome")?;
        return Err(e).context("O programa não pôde ser trocado, e a versão anterior continua");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(exe, fs::Permissions::from_mode(0o755));
    }
    Ok(())
}
fn aside(exe: &File) -> PathBuf {
    let mut name = exe.as_os_str().to_owned();
    name.push(OLD);
    name.into()
}
fn incoming(exe: &File) -> PathBuf {
    let mut name = exe.as_os_str().to_owned();
    name.push(".novo");
    name.into()
}

/// O que fazer depois que a janela fechar: arquivo novo e se o programa abre de novo.
static AFTER: std::sync::Mutex<Option<(PathBuf, bool)>> = std::sync::Mutex::new(None);

/// Chamado no fim do programa, com a janela já fechada.
pub(crate) fn finish() {
    let Some((new, again)) = AFTER.lock().ok().and_then(|mut a| a.take()) else {
        return;
    };
    let done = std::env::current_exe()
        .map_err(anyhow::Error::from)
        .and_then(|exe| {
            swap(&exe, &new)?;
            if again {
                Command::new(&exe).spawn()?;
            }
            Ok(())
        });
    if let Err(e) = done {
        rfd::MessageDialog::new()
            .set_title("Atualização do Cisnel")
            .set_description(crate::plain::explain(&e))
            .show();
    }
}
/// Apaga o que sobrou de uma troca. O programa antigo pode levar um instante para sair.
pub(crate) fn tidy() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    std::thread::spawn(move || {
        let _ = fs::remove_file(incoming(&exe));
        for _ in 0..20 {
            let left = aside(&exe);
            if !left.exists() || fs::remove_file(left).is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    });
}

impl App {
    /// Ao abrir o programa, se a pessoa não desligou a procura.
    pub(crate) fn greet_updates(&mut self, ctx: &egui::Context) {
        tidy();
        if self.settings.seeks() {
            self.look_for_update(ctx, false);
        }
    }
    pub(crate) fn look_for_update(&mut self, ctx: &egui::Context, asked: bool) {
        let up = &mut self.update;
        up.open |= asked;
        up.asked = asked;
        if !matches!(up.stage, Stage::Quiet) {
            return;
        }
        up.answer.clear();
        let Some(name) = project(crate::about::source()) else {
            up.answer = "Esta cópia não tem uma página de versões.".into();
            return;
        };
        let url = format!("https://api.github.com/repos/{name}/releases/latest");
        #[cfg(feature = "ui-preview")]
        let url = std::env::var("CISNEL_VERSOES").unwrap_or(url);
        let (send, news) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let full = components::has("inkscape");
            let _ = send.send(News::Found(look(&url, name, current(), full)));
            ctx.request_repaint();
        });
        up.news = Some(news);
        up.stage = Stage::Looking;
    }
    fn load_update(&mut self, ctx: &egui::Context, new: Release) {
        let up = &mut self.update;
        up.answer.clear();
        let exe = match std::env::current_exe() {
            Ok(exe) => exe,
            Err(e) => {
                up.answer = crate::plain::explain(&e.into());
                up.stage = Stage::Offer(new);
                return;
            }
        };
        up.part = incoming(&exe);
        up.stop = Arc::default();
        let (send, news) = channel();
        let (stop, part, ctx) = (up.stop.clone(), up.part.clone(), ctx.clone());
        let what = new.clone();
        std::thread::spawn(move || {
            let _ = send.send(News::Loaded(load(&what, &part, &stop)));
            ctx.request_repaint();
        });
        up.news = Some(news);
        up.stage = Stage::Loading(new);
    }
    /// Recebe o que a procura ou o download trouxe.
    fn tick_update(&mut self, ctx: &egui::Context) {
        let Some(news) = &self.update.news else {
            return;
        };
        let Ok(news) = news.try_recv() else {
            let wait = Duration::from_millis(250);
            ctx.request_repaint_after(wait);
            return;
        };
        let up = &mut self.update;
        up.news = None;
        let stage = std::mem::take(&mut up.stage);
        match (news, stage) {
            (News::Found(Ok(Some(new))), _) => {
                up.stage = Stage::Offer(new);
                up.open = true;
            }
            (News::Found(Ok(None)), _) if up.asked => {
                up.answer = "Você já tem a versão mais nova.".into();
            }
            (News::Found(Err(e)), _) if up.asked => up.answer = crate::plain::explain(&e),
            // Sem ninguém esperando, uma procura sem resultado não interrompe.
            (News::Found(_), _) => {}
            (News::Loaded(Ok(file)), Stage::Loading(new)) => {
                let waiting = up.open;
                self.message = format!("Versão {} pronta para instalar", dotted(new.version));
                self.update.stage = Stage::Ready(new, file);
                // Quem ficou olhando o andamento quer a versão nova agora.
                if waiting {
                    self.restart_for_update(ctx);
                }
            }
            (News::Loaded(Err(e)), Stage::Loading(new)) => {
                if !up.stop.load(Ordering::Relaxed) {
                    up.answer = crate::plain::explain(&e);
                    up.open = true;
                }
                up.stage = Stage::Offer(new);
            }
            (_, stage) => up.stage = stage,
        }
    }
    /// Fecha pelo caminho de sempre, que pergunta pelos projetos sem salvar.
    fn restart_for_update(&mut self, ctx: &egui::Context) {
        self.update.open = true;
        self.restart = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
    /// Na saída: se há uma versão baixada, a troca acontece com a janela já fechada.
    pub(crate) fn leave_update(&mut self) {
        if let (Stage::Loading(_), Some(news)) = (&self.update.stage, &self.update.news) {
            // O curl não pode ficar baixando sem o programa.
            self.update.stop.store(true, Ordering::Relaxed);
            let _ = news.recv_timeout(Duration::from_secs(2));
        }
        if let Stage::Ready(_, file) = &self.update.stage
            && let Ok(mut after) = AFTER.lock()
        {
            *after = Some((file.clone(), self.restart));
        }
    }
    pub(crate) fn update_window(&mut self, ctx: &egui::Context) {
        self.tick_update(ctx);
        if !self.update.open {
            return;
        }
        let mut next = None;
        let open = crate::dialog::show(ctx, "Atualização", 430., |ui| {
            next = self.update_body(ui);
        });
        self.update.open &= open;
        match next {
            Some(Choice::Install) => {
                if let Stage::Offer(new) = std::mem::take(&mut self.update.stage) {
                    self.load_update(ctx, new);
                }
            }
            Some(Choice::Restart) => self.restart_for_update(ctx),
            Some(Choice::Later) => self.update.open = false,
            Some(Choice::Never) => {
                self.settings.updates = Some(false);
                self.update.open = false;
                self.message =
                    "O Cisnel não procura mais versões sozinho. Mude em Preferências → Geral."
                        .into();
            }
            Some(Choice::Stop) => self.update.stop.store(true, Ordering::Relaxed),
            Some(Choice::Again) => self.look_for_update(ctx, true),
            None => {}
        }
        if !self.update.open {
            self.update.answer.clear();
        }
    }
    fn update_body(&mut self, ui: &mut Ui) -> Option<Choice> {
        let mut next = None;
        ui.spacing_mut().item_spacing = vec2(8., 8.);
        let up = &self.update;
        let now = format!("Você usa a versão {}.", dotted(current()));
        match &up.stage {
            Stage::Quiet => {
                ui.label(if up.answer.is_empty() {
                    &now
                } else {
                    &up.answer
                });
                if !up.answer.is_empty() {
                    note(ui, &now);
                }
                if act(ui, "Procurar de novo").clicked() {
                    next = Some(Choice::Again);
                }
            }
            Stage::Looking => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Procurando uma versão nova…");
                });
            }
            Stage::Offer(new) => {
                let name = format!("O Cisnel {} já saiu", dotted(new.version));
                ui.label(RichText::new(name).font(crate::theme::titulo(16.)));
                note(ui, &format!("{now} O download tem {}.", megas(new.size)));
                if !up.answer.is_empty() {
                    let red = crate::theme::of(ui.ctx()).erro;
                    ui.label(RichText::new(&up.answer).color(red));
                }
                let news = crate::about::simples(&new.notes);
                if !news.is_empty() {
                    title(ui, "O que mudou");
                    egui::ScrollArea::vertical()
                        .max_height((ui.ctx().screen_rect().height() - 360.).clamp(70., 260.))
                        .show(ui, |ui| {
                            for (head, line) in news {
                                let line = match line.strip_prefix("- ") {
                                    Some(item) => format!("• {item}"),
                                    None => line,
                                };
                                let text = RichText::new(line);
                                ui.label(if head { text.strong() } else { text });
                            }
                        });
                }
                if new.smaller {
                    note(
                        ui,
                        "A nova cópia não traz o Inkscape e o Ghostscript. Para abrir CDR, instale o Inkscape. Para EPS, o Ghostscript.",
                    );
                }
                note(
                    ui,
                    "O programa é baixado, conferido e trocado. Projetos e preferências ficam como estão.",
                );
                if primary(ui, "Instalar") {
                    next = Some(Choice::Install);
                }
                ui.columns(2, |ui| {
                    if act(&mut ui[0], "Agora não").clicked() {
                        next = Some(Choice::Later);
                    }
                    let never = act(&mut ui[1], "Não procurar mais")
                        .on_hover_text("Para voltar a procurar, use Preferências → Geral");
                    if never.clicked() {
                        next = Some(Choice::Never);
                    }
                });
            }
            Stage::Loading(new) => {
                let got = fs::metadata(&up.part).map_or(0, |m| m.len());
                let part = got as f32 / new.size as f32;
                ui.label(format!("Baixando o Cisnel {}", dotted(new.version)));
                progress(ui, part);
                note(ui, &format!("{} de {}", megas(got), megas(new.size)));
                note(
                    ui,
                    "Ao terminar, o programa fecha e abre na versão nova. Se houver projeto sem salvar, ele pergunta antes.",
                );
                ui.columns(2, |ui| {
                    let work = act(&mut ui[0], "Continuar usando")
                        .on_hover_text("A troca fica para quando você fechar o programa");
                    if work.clicked() {
                        next = Some(Choice::Later);
                    }
                    if act(&mut ui[1], "Cancelar").clicked() {
                        next = Some(Choice::Stop);
                    }
                });
            }
            Stage::Ready(new, _) => {
                ui.label(format!("O Cisnel {} está pronto.", dotted(new.version)));
                note(ui, "A troca acontece quando o programa fechar.");
                if primary(ui, "Fechar e abrir na versão nova") {
                    next = Some(Choice::Restart);
                }
                if act(ui, "Continuar usando").clicked() {
                    next = Some(Choice::Later);
                }
            }
        }
        next
    }
    /// Escolha e botão nas Preferências.
    pub(crate) fn update_settings(&mut self, ui: &mut Ui) {
        title(ui, "Atualizações");
        let mut seek = self.settings.seeks();
        if ui
            .check(&mut seek, "Procurar versão nova ao abrir o programa")
            .on_hover_text("O Cisnel consulta a página de versões no GitHub. Nada seu é enviado.")
            .changed()
        {
            self.settings.updates = Some(seek);
        }
        if crate::shell::edit_sections::bar(ui, "Procurar agora…", true).clicked() {
            self.settings.show = false;
            let ctx = ui.ctx().clone();
            self.look_for_update(&ctx, true);
        }
    }
}
enum Choice {
    Install,
    Later,
    Never,
    Stop,
    Restart,
    Again,
}
fn megas(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1e6).replace('.', ",")
}
fn progress(ui: &mut Ui, part: f32) {
    let c = crate::theme::of(ui.ctx());
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 8.), egui::Sense::hover());
    ui.painter().rect_filled(r, 4., c.borda);
    let mut done = r;
    done.set_width(r.width() * part.clamp(0.02, 1.));
    ui.painter().rect_filled(done, 4., c.primaria);
}

/// SHA-256 (FIPS 180-4), para conferir o arquivo baixado.
struct Sha256 {
    h: [u32; 8],
    rest: Vec<u8>,
    size: u64,
}
const fn root(n: u32, cube: bool) -> u32 {
    // Parte quebrada da raiz de um número primo, em 32 bits, por busca binária.
    let (mut low, mut high) = (0u128, 1u128 << 40);
    let want = (n as u128) << if cube { 96 } else { 64 };
    while high - low > 1 {
        let m = (low + high) / 2;
        let p = if cube { m * m * m } else { m * m };
        if p <= want { low = m } else { high = m }
    }
    low as u32
}
const fn primes<const N: usize>(cube: bool) -> [u32; N] {
    let mut out = [0; N];
    let (mut i, mut n) = (0, 2);
    while i < N {
        let mut d = 2;
        while d * d <= n && n % d != 0 {
            d += 1;
        }
        if d * d > n {
            out[i] = root(n, cube);
            i += 1;
        }
        n += 1;
    }
    out
}
const K: [u32; 64] = primes(true);
impl Default for Sha256 {
    fn default() -> Self {
        Self {
            h: primes(false),
            rest: vec![],
            size: 0,
        }
    }
}
impl Sha256 {
    fn add(&mut self, data: &[u8]) {
        self.size += data.len() as u64;
        let mut data = data;
        if !self.rest.is_empty() {
            let take = (64 - self.rest.len()).min(data.len());
            self.rest.extend(&data[..take]);
            data = &data[take..];
            if self.rest.len() < 64 {
                return;
            }
            let block = std::mem::take(&mut self.rest);
            self.block(&block);
        }
        let mut blocks = data.chunks_exact(64);
        blocks.by_ref().for_each(|b| self.block(b));
        self.rest.extend(blocks.remainder());
    }
    fn block(&mut self, block: &[u8]) {
        let mut w = [0u32; 64];
        for (w, b) in w.iter_mut().zip(block.chunks_exact(4)) {
            *w = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
        }
        for i in 16..64 {
            let (a, b) = (w[i - 15], w[i - 2]);
            let s0 = a.rotate_right(7) ^ a.rotate_right(18) ^ (a >> 3);
            let s1 = b.rotate_right(17) ^ b.rotate_right(19) ^ (b >> 10);
            w[i] = (w[i - 16].wrapping_add(s0))
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let t1 = (h.wrapping_add(s1))
                .wrapping_add((e & f) ^ (!e & g))
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let t2 = s0.wrapping_add((a & b) ^ (a & c) ^ (b & c));
            (h, g, f, e, d, c, b, a) = (g, f, e, d.wrapping_add(t1), c, b, a, t1.wrapping_add(t2));
        }
        for (x, y) in self.h.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *x = x.wrapping_add(y);
        }
    }
    fn hex(mut self) -> String {
        let bits = self.size * 8;
        let mut end = std::mem::take(&mut self.rest);
        end.push(0x80);
        while end.len() % 64 != 56 {
            end.push(0);
        }
        end.extend(bits.to_be_bytes());
        end.chunks_exact(64).for_each(|b| self.block(b));
        self.h.map(|v| format!("{v:08x}")).concat()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    fn sum(data: &[u8]) -> String {
        let mut s = Sha256::default();
        s.add(data);
        s.hex()
    }
    #[test]
    fn sha256_matches_the_published_examples() {
        assert_eq!(K[0], 0x428a2f98);
        assert_eq!(K[63], 0xc67178f2);
        assert_eq!(
            sum(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sum(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let long = vec![b'a'; 1_000_000];
        let want = "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0";
        assert_eq!(sum(&long), want);
        // Em pedaços de qualquer tamanho dá no mesmo.
        let mut s = Sha256::default();
        long.chunks(777).for_each(|c| s.add(c));
        assert_eq!(s.hex(), want);
    }
    #[test]
    fn versions_and_projects() {
        assert_eq!(version("v0.12.0"), Some([0, 12, 0]));
        assert_eq!(version("1.2.3"), Some([1, 2, 3]));
        assert!(version("v0.12").is_none() && version("v1.2.3-teste").is_none());
        assert!(version("0.10.0") > version("0.9.9"));
        assert!(current() > [0, 0, 0]);
        assert_eq!(project("https://github.com/a/b/"), Some("a/b"));
        for bad in [
            "https://outro.com/a/b",
            "https://github.com/a",
            "https://github.com/a/b?c",
        ] {
            assert_eq!(project(bad), None);
        }
        assert!(project(crate::about::source()).is_some());
    }
    fn page(tag: &str, files: &[(&str, &[u8])], home: &str) -> Vec<u8> {
        let assets: Vec<_> = files
            .iter()
            .map(|(name, data)| {
                serde_json::json!({
                    "name": name, "size": data.len(),
                    "digest": format!("sha256:{}", sum(data)),
                    "browser_download_url": format!("{home}{tag}/{name}"),
                })
            })
            .collect();
        serde_json::to_vec(&serde_json::json!({
            "tag_name": tag, "body": "## Novo\n- Uma coisa", "assets": assets,
        }))
        .unwrap()
    }
    #[test]
    fn only_a_newer_complete_release_is_offered() -> Result<()> {
        const HOME: &str = "https://github.com/a/b/releases/download/";
        let both: &[(&str, &[u8])] = &[(EXE, b"um"), (FULL, b"dois!")];
        let read = |json: &[u8], full| release(json, "a/b", [0, 12, 0], full);
        assert!(read(&page("v0.12.0", both, HOME), false)?.is_none());
        assert!(read(&page("v0.9.0", both, HOME), false)?.is_none());
        let new = read(&page("v0.13.0", both, HOME), false)?.unwrap();
        assert_eq!((new.version, new.size, new.smaller), ([0, 13, 0], 2, false));
        let new = read(&page("v0.13.0", both, HOME), true)?.unwrap();
        assert!(new.url.ends_with(FULL) && !new.smaller);
        let new = read(&page("v0.13.0", &both[..1], HOME), true)?.unwrap();
        assert!(new.url.ends_with(EXE) && new.smaller);
        // Sem o programa, de outro endereço ou sem conferência, nada é oferecido.
        assert!(read(&page("v0.13.0", &[], HOME), false).is_err());
        let other = page("v0.13.0", both, "https://github.com/c/d/releases/download/");
        assert!(read(&other, false).is_err());
        let plain = String::from_utf8(page("v0.13.0", both, HOME))?.replace("sha256:", "md5:");
        assert!(read(plain.as_bytes(), false).is_err());
        assert!(read(b"<html>", false).is_err());
        Ok(())
    }
    /// Servidor que responde sempre a mesma coisa.
    fn serve(code: u16, body: Vec<u8>) -> String {
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = port.local_addr().unwrap();
        std::thread::spawn(move || {
            for link in port.incoming().take(4) {
                let mut link = link.unwrap();
                let _ = link.read(&mut [0; 4096]);
                let size = body.len();
                let _ = write!(
                    link,
                    "HTTP/1.1 {code} X\r\nContent-Length: {size}\r\nConnection: close\r\n\r\n"
                );
                let _ = link.write_all(&body);
            }
        });
        format!("http://{at}/x")
    }
    #[test]
    fn a_new_version_is_downloaded_checked_and_swapped() -> Result<()> {
        const HOME: &str = "https://github.com/a/b/releases/download/";
        // No Windows o arquivo precisa ter a marca de programa.
        let data: Vec<u8> = b"MZ"
            .iter()
            .copied()
            .chain((0..300_000).map(|i| i as u8))
            .collect();
        let json = page("v9.0.0", &[(EXE, &data)], HOME);
        let mut new = look(&serve(200, json), "a/b", [0, 1, 0], false)?.unwrap();
        let missing = look(&serve(404, vec![]), "a/b", [0, 1, 0], false).unwrap_err();
        assert!(missing.to_string().contains("Ainda não há"));
        new.url = serve(200, data.clone());
        let dir = tempfile::tempdir()?;
        let exe = dir.path().join("Cisnel.exe");
        fs::write(&exe, "antigo")?;
        let go = AtomicBool::new(false);
        // Um arquivo trocado no caminho é recusado e some do disco.
        let mut wrong = new.clone();
        wrong.sha = sum(b"outro");
        assert!(load(&wrong, &incoming(&exe), &go).is_err());
        let mut short = new.clone();
        short.size += 1;
        assert!(load(&short, &incoming(&exe), &go).is_err());
        assert_eq!(fs::read_dir(dir.path())?.count(), 1);
        let file = load(&new, &incoming(&exe), &go)?;
        assert_eq!(fs::read(&exe)?, b"antigo");
        swap(&exe, &file)?;
        assert_eq!(fs::read(&exe)?, data);
        assert_eq!(fs::read(aside(&exe))?, b"antigo");
        // Se a troca falha, a versão anterior volta para o lugar.
        assert!(swap(&exe, &dir.path().join("nada")).is_err());
        assert_eq!(fs::read(&exe)?, data);
        Ok(())
    }
    #[test]
    fn the_window_asks_and_never_means_never() {
        let ctx = egui::Context::default();
        crate::ui::style(&ctx);
        for size in [vec2(780., 480.), vec2(1366., 768.)] {
            let mut app = App::default();
            app.new_design();
            assert!(app.settings.seeks());
            let mut news = String::from("## O que mudou\n");
            (0..40).for_each(|i| news += &format!("- Mudança número {i}\n"));
            app.update.stage = Stage::Offer(Release {
                version: [9, 0, 0],
                notes: news,
                url: String::new(),
                size: 50_000_000,
                sha: String::new(),
                smaller: true,
            });
            app.update.open = true;
            let click = |app: &mut App, label: &str| {
                let frame = |app: &mut App, events| {
                    let input = egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(Default::default(), size)),
                        events,
                        ..Default::default()
                    };
                    ctx.run(input, |ctx| app.render(ctx))
                };
                for _ in 0..3 {
                    frame(app, vec![]);
                }
                let out = frame(app, vec![]);
                let find = |s: &egui::epaint::ClippedShape| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == label => {
                        let r = t.galley.rect.translate(t.pos.to_vec2());
                        (s.clip_rect.contains(r.min) && s.clip_rect.contains(r.max))
                            .then(|| r.center())
                    }
                    _ => None,
                };
                let pos = out.shapes.iter().rev().find_map(find).expect(label);
                for pressed in [true, false] {
                    frame(app, vec![egui::Event::PointerMoved(pos)]);
                    let button = egui::PointerButton::Primary;
                    let modifiers = Default::default();
                    frame(
                        app,
                        vec![egui::Event::PointerButton {
                            pos,
                            button,
                            pressed,
                            modifiers,
                        }],
                    );
                }
            };
            click(&mut app, "Agora não");
            assert!(!app.update.open && app.settings.seeks());
            app.update.open = true;
            click(&mut app, "Não procurar mais");
            assert!(!app.update.open && !app.settings.seeks());
            // Ao abrir de novo, nada é procurado.
            app.update.stage = Stage::Quiet;
            app.greet_updates(&ctx);
            assert!(matches!(app.update.stage, Stage::Quiet) && app.update.news.is_none());
        }
    }
}
