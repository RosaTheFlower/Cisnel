// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

type Sheet = (String, Vec<Job>);
struct Lane {
    device: String,
    sheets: Vec<Sheet>,
}

fn lanes(plan: Vec<(String, String, Job)>) -> Vec<Lane> {
    let mut out: Vec<Lane> = vec![];
    for (device, label, job) in plan {
        let sheet = (label, job.parts());
        if let Some(line) = out.iter_mut().find(|line| line.device == device) {
            line.sheets.push(sheet);
        } else {
            out.push(Lane {
                device,
                sheets: vec![sheet],
            });
        }
    }
    out
}

fn produce(
    sheets: &[Sheet],
    mut confirm: impl FnMut(String) -> bool,
    mut send: impl FnMut(&Job) -> Result<String>,
) -> Result<Finish> {
    let mut completed = Vec::new();
    for (page, (label, blocks)) in sheets.iter().enumerate() {
        for (index, part) in blocks.iter().enumerate() {
            if page > 0 || index > 0 {
                let prompt = if index == 0 {
                    "Carregue a próxima folha."
                } else {
                    "Troque a ferramenta ou o material."
                };
                let settings = part
                    .stages
                    .iter()
                    .map(|op| op.stage.describe())
                    .collect::<Vec<_>>()
                    .join("\n");
                if !confirm(format!(
                    "{label}\nFolha {} de {}, parte {} de {}\n\n{prompt}\n{settings}\n\nEncoste a folha no mesmo canto da base antes de continuar. “Não” cancela o que falta nesta máquina.",
                    page + 1,
                    sheets.len(),
                    index + 1,
                    blocks.len()
                )) {
                    completed.push("O que faltava foi cancelado".into());
                    return Ok(Finish::Cancelled(completed.join(" • ")));
                }
            }
            let mut result = send(part);
            if sheets.len() > 1 || blocks.len() > 1 {
                result = result.with_context(|| {
                    format!(
                        "Folha {} de {}, parte {} de {}",
                        page + 1,
                        sheets.len(),
                        index + 1,
                        blocks.len()
                    )
                });
            }
            let result = result?;
            completed.push(if sheets.len() > 1 {
                format!("Folha {}: {result}", page + 1)
            } else {
                result
            });
        }
    }
    Ok(Finish::Sent(completed.join(" • ")))
}

pub(super) fn start(
    fleet: &mut Fleet,
    ctx: &egui::Context,
    plan: Vec<(String, String, Job)>,
    simulate: bool,
) {
    use std::sync::{
        Arc, Barrier,
        atomic::{AtomicBool, Ordering},
    };
    let lines = lanes(plan);
    let gate = Arc::new(Barrier::new(lines.len()));
    let failed = Arc::new(AtomicBool::new(false));
    for Lane { device, mut sheets } in lines {
        let label = if sheets.len() == 1 {
            sheets[0].0.clone()
        } else {
            format!("{device} • {} folhas", sheets.len())
        };
        let (gate, failed, ctx) = (gate.clone(), failed.clone(), ctx.clone());
        let task = std::thread::spawn(move || {
            let many = sheets.len() > 1;
            let results = sheets
                .iter_mut()
                .enumerate()
                .map(|(i, (_, parts))| {
                    let done = simulate_parts(parts);
                    if many {
                        done.with_context(|| format!("Folha {} na simulação", i + 1))
                    } else {
                        done
                    }
                })
                .collect::<Result<Vec<_>>>();
            ctx.request_repaint();
            if simulate {
                return results.map(|v| Finish::Simulated(v.join(" • ")));
            }
            if results.is_err() {
                failed.store(true, Ordering::SeqCst);
            }
            gate.wait();
            results?;
            ensure!(
                !failed.load(Ordering::SeqCst),
                "Nada foi cortado, porque outro trabalho da fila falhou na simulação."
            );
            produce(
                &sheets,
                |details| {
                    rfd::MessageDialog::new()
                        .set_title("Continuar o corte?")
                        .set_description(details)
                        .set_buttons(rfd::MessageButtons::YesNo)
                        .show()
                        == rfd::MessageDialogResult::Yes
                },
                send_job,
            )
        });
        fleet.runs.push(Run {
            device,
            label,
            task,
        });
    }
}

#[test]
fn parallel_lanes_keep_sheet_order_and_stop_on_cancel() -> Result<()> {
    let mut doc = Doc::default();
    doc.shapes
        .push(Shape::new("Linha", vec![vec![[1., 1.], [2., 2.]]], INK));
    let setup = Setup::default();
    let mut plan = vec![];
    for (device, name) in [("A", "1"), ("B", "2"), ("A", "3"), ("A", "4")] {
        plan.push((device.into(), name.into(), job(&doc, &setup, true)?));
    }
    let lines = lanes(plan);
    assert_eq!(lines.len(), 2);
    let sheets = &lines[0].sheets;
    assert_eq!(
        sheets.iter().map(|s| s.0.as_str()).collect::<Vec<_>>(),
        ["1", "3", "4"]
    );
    let mut sent = 0;
    let result = produce(
        sheets,
        |prompt| prompt.starts_with('3'),
        |_| {
            sent += 1;
            Ok("ok".into())
        },
    )?;
    assert_eq!(sent, 2);
    assert!(matches!(result, Finish::Cancelled(_)));
    let mut attempts = 0;
    assert!(
        produce(
            sheets,
            |_| true,
            |_| {
                attempts += 1;
                anyhow::bail!("Falha simulada")
            }
        )
        .is_err()
    );
    assert_eq!(attempts, 1);
    Ok(())
}
