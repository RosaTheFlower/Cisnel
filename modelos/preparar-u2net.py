# SPDX-License-Identifier: GPL-3.0-or-later
"""Prepara o modelo do Remover fundo a partir do u2net.onnx original.

O original vem de https://github.com/danielgatis/rembg/releases/download/v0.0.0/u2net.onnx
(MD5 60024c5c889badc19c04ad937298a77b), conversão dos pesos publicados em
https://github.com/xuebinqin/U-2-Net sob a licença Apache-2.0.

Mudanças feitas aqui, sem treinar nada de novo:
1. o gráfico é simplificado para a entrada fixa de 320 x 320;
2. só fica a saída principal, e as onze etapas da rede ganham nome;
3. as convoluções grandes passam de 32 para 8 bits, com um passo por canal de saída.

O aplicativo não usa este arquivo. Requer: pip install onnx onnxruntime numpy
uso: python preparar-u2net.py u2net.onnx u2net-8bits.onnx
"""
import hashlib
import os
import sys

import numpy as np
import onnx
import onnxruntime as ort
from onnx import helper, numpy_helper, version_converter

source, target = sys.argv[1:3]
with open(source, "rb") as f:
    if hashlib.md5(f.read()).hexdigest() != "60024c5c889badc19c04ad937298a77b":
        sys.exit("O arquivo de entrada não é o u2net.onnx original.")
draft = target + ".tmp"
# A versão 13 do ONNX trouxe o passo por canal.
onnx.save(version_converter.convert_version(onnx.load(source), 13), draft)
options = ort.SessionOptions()
options.log_severity_level = 3
options.graph_optimization_level = ort.GraphOptimizationLevel.ORT_ENABLE_BASIC
options.optimized_model_filepath = draft
ort.InferenceSession(onnx.load(draft).SerializeToString(), options)
model = onnx.load(draft)
os.remove(draft)
graph = model.graph

del graph.output[1:]
needed, nodes = {graph.output[0].name}, []
for node in reversed(graph.node):
    if any(name in needed for name in node.output):
        nodes.append(node)
        needed.update(node.input)
nodes.reverse()

# Cada bloco da rede termina em uma soma: são os pontos de pausa do aplicativo.
names = {graph.input[0].name: "foto", graph.output[0].name: "mapa"}
for i, node in enumerate(n for n in nodes if n.op_type == "Add"):
    names[node.output[0]] = f"etapa{i + 1}"
for node in nodes:
    node.input[:] = [names.get(n, n) for n in node.input]
    node.output[:] = [names.get(n, n) for n in node.output]
graph.input[0].name, graph.output[0].name = "foto", "mapa"

TOP = 127
weights, unpack = [], []
for item in graph.initializer:
    if item.name not in needed:
        continue
    value = numpy_helper.to_array(item)
    if value.ndim != 4 or value.size <= 40_000:
        weights.append(item)
        continue
    flat = value.reshape(len(value), -1)
    peak = np.abs(flat).max(1)
    step, least = peak / TOP, np.full(len(flat), np.inf)
    # Para cada canal, o passo com o menor erro quadrado.
    for cut in np.arange(0.4, 1.001, 0.04):
        trial = np.maximum(peak * cut / TOP, 1e-12)
        packed = np.clip(np.round(flat / trial[:, None]), -TOP, TOP)
        error = ((packed * trial[:, None] - flat) ** 2).sum(1)
        step = np.where(error < least, trial, step)
        least = np.minimum(error, least)
    shape = (-1, 1, 1, 1)
    packed = np.clip(np.round(value / step.reshape(shape)), -TOP, TOP).astype(np.int8)
    parts = [packed, step.astype(np.float32), np.zeros(len(step), np.int8)]
    labels = [f"{item.name}_{k}" for k in ("pesos", "passo", "zero")]
    weights += [numpy_helper.from_array(p, n) for p, n in zip(parts, labels)]
    unpack.append(helper.make_node("DequantizeLinear", labels, [item.name], axis=0))
del graph.initializer[:], graph.node[:], graph.value_info[:]
graph.initializer.extend(weights)
graph.node.extend(unpack + nodes)
for entry in list(model.opset_import):
    if entry.domain:
        model.opset_import.remove(entry)
model.doc_string = (
    "U2-Net, de Xuebin Qin e outros, licenca Apache-2.0. "
    "Modificado: grafico simplificado e pesos em 8 bits (preparar-u2net.py)."
)
onnx.checker.check_model(model)
onnx.save(model, target)
print(os.path.getsize(target), hashlib.sha256(open(target, "rb").read()).hexdigest())
