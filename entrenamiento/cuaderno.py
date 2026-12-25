"""Escribe `entender.ipynb` a partir de las celdas de este archivo, sin resultados guardados. Uso: python cuaderno.py"""
import ast, json, os

T, C = 'markdown', 'code'
CELDAS = [
(T, '''# Órbita: entender qué pide el cliente

Ajusta un modelo pequeño de significado con las frases del repositorio y con mensajes reales, y mide cuánto entiende de charlas que nunca vio.

1. Entorno de ejecución → Cambiar tipo → **GPU T4**.
2. Entorno de ejecución → **Ejecutar todas**. Cuando lo pida, sube `entender.zip`.
3. Al final se descarga `entender-listo.zip`. Los mensajes no salen de este Colab: ese archivo lleva el modelo y los números.'''),
(C, '''!pip -q install onnx onnxruntime onnxscript
import collections, io, json, random, re, time, unicodedata, zipfile
import numpy as np, torch
from google.colab import files
assert torch.cuda.is_available(), 'Falta la GPU: Entorno de ejecución → Cambiar tipo → GPU T4'
z = zipfile.ZipFile(io.BytesIO(next(iter(files.upload().values()))))
print(z.namelist())'''),
(C, '''MODELO = 'intfloat/multilingual-e5-small'
VUELTAS, LOTE, LARGO, SEMILLAS = 6, 32, 64, (1, 2, 3)   # Fijados antes de ver el examen.

def secciones(texto):
    tema = None
    for l in texto.splitlines():
        l = l.strip()
        if l.startswith('[') and l.endswith(']'): tema = l[1:-1]
        elif l and l[0] != '#': yield tema, l

leer = lambda n: z.read(n).decode('utf-8')
frases = [(t, l) for n in ('semillas.txt', 'lecciones.txt') for t, l in secciones(leer(n))]
estudio, examen = json.loads(leer('reales-estudio.json')), json.loads(leer('reales-examen.json'))
ciegos = {n: [{'t': l, 'e': [t]} for t, l in secciones(leer(n))] for n in z.namelist() if n.startswith('examen-ciego')}
limpio = lambda t: re.sub(r'\\s+', ' ', ''.join(c for c in unicodedata.normalize('NFD', t.lower()) if c == '\\u0303' or unicodedata.category(c) != 'Mn')).strip()
fuera = {limpio(x['t']) for v in (examen, *ciegos.values()) for x in v}
estudio = [x for x in estudio if limpio(x['t']) not in fuera]
frases = [(t, l) for t, l in frases if limpio(l) not in fuera]
temas = sorted({t for t, _ in frases} | {e for x in estudio for e in x['e']})
ix = {t: i for i, t in enumerate(temas)}
print(len(temas), 'temas ·', len(frases), 'frases ·', len(estudio), 'reales de estudio ·', len(examen), 'reales de examen')'''),
(C, '''LLENA = {'m': 'corsa sail aveo spark vitara logan twingo megane accent golf captiva dmax cerato forsa sentra'.split(), 'marca': 'chevrolet kia suzuki toyota renault peugeot nissan hyundai'.split(),
         'p': ['3500', '4 mil', '2800', '$3.900', '5000', 'tres mil'], 'd': ['mañana', 'el sábado', 'el domingo', 'el lunes', 'hoy'], 'a': ['2008', '2010', '2015', '99'],
         'c': 'azul rojo blanco gris negro plomo'.split(), 'ciudad': 'ambato guayaquil loja manta ibarra riobamba'.split()}
SUENAN = [('v', 'b'), ('b', 'v'), ('z', 's'), ('s', 'z'), ('c', 's'), ('ll', 'y'), ('h', ''), ('qu', 'k'), ('g', 'j'), ('j', 'g')]

def descuidada(t, a):
    """Como la escribiría alguien apurado."""
    p = limpio(t).split()
    for i, w in enumerate(p):
        if len(w) > 3 and a.random() < .16:
            j = 1 + a.randrange(len(w) - 1)
            p[i] = w.replace(*a.choice(SUENAN), 1) if a.random() < .5 else w[:j] + w[j + 1:] if a.random() < .5 else w[:j] + w[j - 1] + w[j:]
    if len(p) > 4 and a.random() < .1: p.pop(a.randrange(len(p)))
    return ' '.join(p)

def ejemplos(con_reales, a):
    v = []
    for t, l in frases:
        for _ in range(2 if '{' in l else 1):
            s = re.sub(r'\\{(\\w+)\\}', lambda m: a.choice(LLENA.get(m[1], ['ese'])), l)
            v += [(s, [t]), (descuidada(s, a), [t])]
    if con_reales:
        for x in estudio: v += [(x['t'], x['e'])] + [(descuidada(x['t'], a), x['e']) for _ in range(3)]
    a.shuffle(v)
    return v'''),
(C, '''from transformers import AutoModel, AutoTokenizer, get_linear_schedule_with_warmup
tok = AutoTokenizer.from_pretrained(MODELO)

class Lector(torch.nn.Module):
    def __init__(self):
        super().__init__()
        self.base = AutoModel.from_pretrained(MODELO, attn_implementation='eager')
        self.sale = torch.nn.Linear(self.base.config.hidden_size, len(temas))
    def forward(self, input_ids, attention_mask):
        h = self.base(input_ids=input_ids, attention_mask=attention_mask).last_hidden_state
        w = attention_mask.unsqueeze(-1).to(h.dtype)
        return self.sale((h * w).sum(1) / w.sum(1))

def fichas(v):
    e = tok(['query: ' + t.lower() for t in v], padding=True, truncation=True, max_length=LARGO, return_tensors='pt')
    return e['input_ids'], e['attention_mask']

def entrenar(con_reales, semilla):
    random.seed(semilla); torch.manual_seed(semilla)
    v, m = ejemplos(con_reales, random.Random(semilla)), Lector().cuda()
    cuantos = collections.Counter(e for _, es in v for e in es)
    peso = torch.tensor([1 / max(cuantos[t], 1) ** .5 for t in temas]).cuda(); peso /= peso.mean()
    o = torch.optim.AdamW([{'params': m.base.parameters(), 'lr': 3e-5}, {'params': m.sale.parameters(), 'lr': 1e-3}], weight_decay=.01)
    pasos = VUELTAS * -(-len(v) // LOTE)
    s = get_linear_schedule_with_warmup(o, pasos // 10, pasos)
    m.train()
    for vuelta in range(VUELTAS):
        random.shuffle(v); suma = 0.
        for i in range(0, len(v), LOTE):
            lote = v[i:i + LOTE]; ids, mas = fichas([t for t, _ in lote])
            y = torch.zeros(len(lote), len(temas)).cuda()
            for k, (_, es) in enumerate(lote): y[k, [ix[e] for e in es]] = 1
            with torch.autocast('cuda', dtype=torch.float16): l = m(ids.cuda(), mas.cuda())
            # Vale cualquiera de los temas anotados.
            falta = -torch.logsumexp(torch.log_softmax(l.float(), -1).masked_fill(y == 0, -1e9), -1)
            w = (y * peso).sum(-1) / y.sum(-1); perdida = (falta * w).sum() / w.sum()
            escala.scale(perdida).backward(); escala.unscale_(o); torch.nn.utils.clip_grad_norm_(m.parameters(), 1.)
            escala.step(o); escala.update(); o.zero_grad(); s.step(); suma += perdida.item() * len(lote)
        print(f'   vuelta {vuelta + 1}: {suma / len(v):.3f}')
    return m.eval()

escala = torch.amp.GradScaler('cuda')
IGUALES = [{'visita', 'dia', 'prueba', 'viene'}, {'catalogo', 'tipo'}, {'negociable', 'oferta'}, {'precio', 'disponible', 'interes'}, {'credito', 'contado'}, {'dato', 'tecnico'}, {'viaje', 'terminal'},
           {'mira', 'despues'}, {'aplaza', 'trabaja', 'despues'}, {'ubicacion', 'terminal'}, {'estado', 'dano'}, {'fotos', 'interior'}, {'consejo', 'tipo'}]
vale = lambda debia, dijo: debia == dijo or any(debia in g and dijo in g for g in IGUALES)

def leer_con(m, v):
    p = []
    with torch.no_grad():
        for i in range(0, len(v), 64):
            ids, mas = fichas(v[i:i + 64]); p.append(torch.softmax(m(ids.cuda(), mas.cuda()).float(), -1).cpu().numpy())
    return np.concatenate(p)

def nota(p, v):
    ok = np.array([any(vale(e, temas[i]) for e in x['e']) for i, x in zip(p.argmax(1), v)]); c = p.max(1)
    return {'de': len(v), 'bien': int(ok.sum()), 'por_ciento': round(100 * float(ok.mean()), 1),
            'seguro': {str(u): {'bien': int((ok & (c >= u)).sum()), 'mal': int((~ok & (c >= u)).sum())} for u in (.5, .7, .8, .9)}}

EXAMENES = {'reales': examen, 'reales-dificiles': [x for x in examen if x['dificil'] and x['e'][0] != 'nada'], **ciegos}
# Lo que sacaría quien contesta siempre el mismo tema, sin leer: por debajo de esto una nota no vale nada.
sin_leer = {n: max(round(100 * float(np.mean([any(vale(e, t) for e in x['e']) for x in v])), 1) for t in temas) for n, v in EXAMENES.items()}
print('sin leer:', sin_leer)'''),
(C, '''# Con y sin los mensajes reales: así se ve cuánto enseñan. La prueba se repite con tres semillas para no creerle a la suerte.
notas, elegido = [], None
for con_reales in (False, True):
    for semilla in SEMILLAS:
        t0 = time.time(); print('con reales' if con_reales else 'solo frases', '· semilla', semilla)
        m = entrenar(con_reales, semilla)
        r = {n: nota(leer_con(m, [x['t'] for x in v]), v) for n, v in EXAMENES.items()}
        notas.append({'con_reales': con_reales, 'semilla': semilla, 'segundos': round(time.time() - t0), 'notas': r})
        print('  ', {n: x['por_ciento'] for n, x in r.items()})
        # Se guarda siempre el de la primera semilla con reales, no el que mejor salió en el examen.
        if con_reales and semilla == SEMILLAS[0]: elegido = m.cpu()
        del m; torch.cuda.empty_cache()
for c in (False, True):
    print('con reales ' if c else 'solo frases', {n: round(float(np.mean([x['notas'][n]['por_ciento'] for x in notas if x['con_reales'] == c])), 1) for n in EXAMENES})'''),
(C, '''from onnxruntime.quantization import QuantType, quantize_dynamic
import onnxruntime as ort
ids, mas = fichas(['tiene el sail', 'dónde están ubicados?'])
eje = {0: 'n', 1: 'largo'}
torch.onnx.export(elegido.float(), (ids, mas), 'entero.onnx', input_names=['input_ids', 'attention_mask'], output_names=['temas'], dynamic_axes={'input_ids': eje, 'attention_mask': eje, 'temas': {0: 'n'}}, opset_version=17, dynamo=False)
quantize_dynamic('entero.onnx', 'entender.onnx', weight_type=QuantType.QInt8)

def con_onnx(ruta, v):
    s, p = ort.InferenceSession(ruta, providers=['CPUExecutionProvider']), []
    for t in v:   # De uno en uno, como en la PC.
        i, a = fichas([t]); l = s.run(None, {'input_ids': i.numpy(), 'attention_mask': a.numpy()})[0]
        e = np.exp(l - l.max(-1, keepdims=True)); p.append(e / e.sum(-1, keepdims=True))
    return np.concatenate(p)

exportado = {r: {n: nota(con_onnx(r, [x['t'] for x in v]), v) for n, v in EXAMENES.items()} for r in ('entero.onnx', 'entender.onnx')}
for r, x in exportado.items(): print(r, {n: y['por_ciento'] for n, y in x.items()})'''),
(C, '''tok.save_pretrained('fichas')
with zipfile.ZipFile('entender-listo.zip', 'w', zipfile.ZIP_DEFLATED) as s:
    s.write('entender.onnx'); s.write('fichas/tokenizer.json', 'tokenizer.json')
    s.writestr('temas.json', json.dumps(temas, ensure_ascii=False))
    s.writestr('notas.json', json.dumps({'modelo': MODELO, 'vueltas': VUELTAS, 'sin_leer': sin_leer, 'entrenamientos': notas, 'exportado': exportado}, ensure_ascii=False, indent=1))
files.download('entender-listo.zip')'''),
]
for tipo, t in CELDAS:
    if tipo == C:
        ast.parse('\n'.join(l for l in t.splitlines() if not l.startswith('!')))
celda = lambda n, tipo, t: {'cell_type': tipo, 'id': f'c{n}', 'metadata': {}, 'source': t.splitlines(True), **({'execution_count': None, 'outputs': []} if tipo == C else {})}
nb = {'cells': [celda(n, *c) for n, c in enumerate(CELDAS)], 'metadata': {'accelerator': 'GPU', 'colab': {'gpuType': 'T4'}, 'kernelspec': {'name': 'python3', 'display_name': 'Python 3'}}, 'nbformat': 4, 'nbformat_minor': 5}
with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'entender.ipynb'), 'w', encoding='utf-8', newline='\n') as f:
    json.dump(nb, f, ensure_ascii=False, indent=1); f.write('\n')
