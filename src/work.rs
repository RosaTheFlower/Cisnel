// SPDX-License-Identifier: GPL-3.0-or-later
//! Trabalho demorado fora da tela: ler arquivo grande, exportar, imprimir. A janela segue viva,
//! com o aviso na faixa de baixo, e o resultado entra no programa quando fica pronto.
use super::*;
use std::thread::JoinHandle;

/// O que fazer com o resultado, já de volta ao programa.
pub type Done = Box<dyn FnOnce(&mut App) -> Result<()> + Send>;
struct Job {
    label: String,
    worker: JoinHandle<Result<Done>>,
}
#[derive(Default)]
pub struct Work {
    jobs: Vec<Job>,
    /// Só existe com a janela aberta. Sem ela, o trabalho é feito na hora.
    ctx: Option<egui::Context>,
}
impl Work {
    pub fn busy(&self) -> bool {
        !self.jobs.is_empty()
    }
    pub fn doing(&self, label: &str) -> bool {
        self.jobs.iter().any(|j| j.label == label)
    }
    /// Texto do aviso, com o trabalho mais antigo.
    pub fn notice(&self) -> Option<String> {
        let first = &self.jobs.first()?.label;
        Some(match self.jobs.len() {
            1 => format!("{first}…"),
            n => format!("{first}… e mais {}", n - 1),
        })
    }
}
impl App {
    pub(crate) fn work(
        &mut self,
        label: &str,
        job: impl FnOnce() -> Result<Done> + Send + 'static,
    ) -> Result<()> {
        let Some(ctx) = self.work.ctx.clone() else {
            return job()?(self);
        };
        let worker = std::thread::spawn(move || {
            // Um arquivo que derruba a leitura não deixa o aviso preso na tela.
            let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
            ctx.request_repaint();
            done.unwrap_or_else(|_| Err(anyhow::anyhow!("Falha interna")))
        });
        self.work.jobs.push(Job {
            label: label.into(),
            worker,
        });
        Ok(())
    }
    /// Recebe o que ficou pronto desde o último quadro.
    pub(crate) fn tick_work(&mut self, ctx: &egui::Context) {
        self.work.ctx = Some(ctx.clone());
        // Um resultado não entra no meio de um arraste.
        if self.gesture.is_some() || self.pressing {
            return;
        }
        while let Some(i) = (self.work.jobs.iter()).position(|j| j.worker.is_finished()) {
            let job = self.work.jobs.remove(i);
            let done = job.worker.join().expect("o trabalho não derruba a linha");
            self.run(|a| done.with_context(|| job.label)?(a));
        }
        if self.work.busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }
}

#[test]
fn long_work_keeps_the_window_alive() -> Result<()> {
    let mut app = App::default();
    // Sem janela, na hora.
    let say = |text: &'static str| -> Done {
        Box::new(move |a| {
            a.message = text.into();
            Ok(())
        })
    };
    app.work("Lendo", move || Ok(say("pronto")))?;
    assert_eq!(app.message, "pronto");
    let ctx = egui::Context::default();
    app.tick_work(&ctx);
    let (go, wait) = std::sync::mpsc::channel::<()>();
    app.work("Lendo", move || {
        wait.recv()?;
        Ok(say("chegou"))
    })?;
    app.work("Quebrado", || panic!("arquivo ruim"))?;
    app.tick_work(&ctx);
    assert!(app.work.doing("Lendo") && app.message == "pronto");
    assert!(app.work.notice().unwrap().starts_with("Lendo…"));
    go.send(())?;
    while app.work.busy() {
        app.tick_work(&ctx);
        std::thread::yield_now();
    }
    assert_eq!(app.message, "chegou");
    assert!(app.error.unwrap().starts_with("Quebrado"));
    Ok(())
}
/// Quanto a janela espera ao abrir uma foto grande. Só mede com CISNEL_MEDIR ligado.
#[test]
fn time_a_large_photo() -> Result<()> {
    if std::env::var_os("CISNEL_MEDIR").is_none() {
        return Ok(());
    }
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("foto.jpg");
    image::RgbImage::from_fn(6000, 4000, |x, y| {
        image::Rgb([(x / 9) as u8, (y / 7) as u8, (x * y / 977) as u8])
    })
    .save(&path)?;
    let now = std::time::Instant::now;
    let ms = |t: std::time::Instant| t.elapsed().as_secs_f64() * 1000.;
    let mut app = App::default();
    let ctx = egui::Context::default();
    crate::ui::style(&ctx);
    app.tick_work(&ctx);
    let start = now();
    app.load_later(path, false)?;
    println!("pedir: {:.1} ms", ms(start));
    let mut worst = 0_f64;
    let mut frames = 0;
    while app.work.busy()
        || frames < 3
        || app
            .doc
            .shapes
            .iter()
            .any(|s| app.images.is_loading(s.raster.as_ref().unwrap()))
    {
        let t = now();
        app.tick_work(&ctx);
        let _ = ctx.run(Default::default(), |ctx| app.render(ctx));
        worst = worst.max(ms(t));
        frames += 1;
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    println!(
        "pronta em {:.0} ms, {frames} quadros, o pior com {worst:.1} ms",
        ms(start)
    );
    let t = now();
    app.open_studio();
    println!("pedir o Avançado: {:.1} ms", ms(t));
    worst = 0.;
    while !app.arte.open {
        let t = now();
        app.tick_work(&ctx);
        worst = worst.max(ms(t));
    }
    println!("aberto, o pior quadro com {worst:.1} ms");
    let t = now();
    app.close_studio();
    println!("fechar: {:.1} ms", ms(t));
    Ok(())
}
