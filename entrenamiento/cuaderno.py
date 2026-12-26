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
import collections, io, json, os, random, re, time, unicodedata, zipfile, zlib
import numpy as np, torch
from google.colab import files
assert torch.cuda.is_available(), 'Falta la GPU: Entorno de ejecución → Cambiar tipo → GPU T4'
z = zipfile.ZipFile('entender.zip' if os.path.exists('entender.zip') else io.BytesIO(next(iter(files.upload().values()))))
print(z.namelist())'''),
(C, '''MODELO = 'intfloat/multilingual-e5-small'
VUELTAS, LOTE, LARGO, SEMILLAS = 8, 32, 64, (1, 2, 3)   # Con 6, 12 y 24 vueltas salió lo mismo (71,2, 70,7 y 71,0 %).
# Tres maneras de estudiar. Cuál sirve se decide más abajo, sin mirar el examen.
MANERAS = {'suelto': (False, False), 'con relleno': (False, True), 'con lo de antes': (True, True)}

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

RELLENO = ['hola', 'buenas tardes', 'hola buenas noches', 'amigo', 'disculpe', 'una pregunta', 'mi estimado', 'oiga', 'es que quería saber', 'porfa', 'a ver', 'ya pero']
SOLOS = {'saludo', 'cortesia', 'nada', 'si', 'no', 'otro', 'aclara', 'despues'}

def juntar(t, es, a):
    """La gente no escribe la pregunta sola: viene con un saludo, una muletilla o dos mensajes pegados."""
    if a.random() > .3 or set(es) & SOLOS: return t
    return f'{a.choice(RELLENO)} {t}' if a.random() < .7 else f'{t} {a.choice(RELLENO)}'

def ejemplos(reales, a, manera):
    contexto, relleno = MANERAS[manera]
    v = [(juntar(t, e, a) if relleno else t, e, c if contexto else '') for t, e, c in sueltos(reales, a)]
    a.shuffle(v)
    return v

def sueltos(reales, a):
    v, charlas = [], [x['antes'] for x in reales if x['antes']] or ['']
    for t, l in frases:
        for _ in range(2 if '{' in l else 1):
            s = re.sub(r'\\{(\\w+)\\}', lambda m: a.choice(LLENA.get(m[1], ['ese'])), l)
            # A veces con lo que se dijo en otra charla: lo de antes ayuda, pero no manda sobre lo que el mensaje dice claro.
            v += [(w, [t], a.choice(charlas) if a.random() < .3 else '') for w in (s, descuidada(s, a))]
    for x in reales: v += [(x['t'], x['e'], x['antes'])] + [(descuidada(x['t'], a), x['e'], x['antes'] if a.random() < .7 else '') for _ in range(3)]
    return v'''),
(C, '''from transformers import AutoModel, AutoTokenizer, get_linear_schedule_with_warmup
tok = AutoTokenizer.from_pretrained(MODELO)

class Lector(torch.nn.Module):
    def __init__(self):
        super().__init__()
        self.base = AutoModel.from_pretrained(MODELO, attn_implementation='eager')
        self.sale = torch.nn.Linear(self.base.config.hidden_size, len(temas))
    def forward(self, input_ids, attention_mask, suyo):
        h = self.base(input_ids=input_ids, attention_mask=attention_mask).last_hidden_state
        w = suyo.unsqueeze(-1).to(h.dtype)   # Lee todo, pero resume solo lo que escribió el cliente.
        return self.sale((h * w).sum(1) / w.sum(1))

def fichas(v):
    """Cada uno es (mensaje, lo de antes). El mensaje va primero y lo de antes después: sin contexto queda igual que un mensaje suelto."""
    filas = []
    for t, antes in v:
        m = tok('query: ' + t.lower(), truncation=True, max_length=LARGO)['input_ids']
        c = tok(antes.lower(), add_special_tokens=False)['input_ids'][-LARGO + 1:] + [tok.sep_token_id] if antes else []
        filas.append((m + c, len(m)))
    n = max(len(f) for f, _ in filas)
    ids = torch.tensor([f + [tok.pad_token_id] * (n - len(f)) for f, _ in filas])
    return ids, torch.tensor([[1] * len(f) + [0] * (n - len(f)) for f, _ in filas]), torch.tensor([[1] * k + [0] * (n - k) for _, k in filas])

def entrenar(reales, semilla, manera, vueltas=VUELTAS):
    random.seed(semilla); torch.manual_seed(semilla)
    a = random.Random(semilla); v, m = ejemplos(reales, a, manera), Lector().cuda()
    cuantos = collections.Counter(e for _, es, _ in v for e in es)
    peso = torch.tensor([1 / max(cuantos[t], 1) ** .5 for t in temas]).cuda(); peso /= peso.mean()
    o = torch.optim.AdamW([{'params': m.base.parameters(), 'lr': 3e-5}, {'params': m.sale.parameters(), 'lr': 1e-3}], weight_decay=.01)
    pasos = vueltas * -(-len(v) // LOTE)
    s = get_linear_schedule_with_warmup(o, pasos // 10, pasos)
    m.train()
    for vuelta in range(vueltas):
        if vuelta: v = ejemplos(reales, a, manera)   # Cada vuelta, con otras faltas de ortografía y otros carros.
        suma = 0.
        for i in range(0, len(v), LOTE):
            lote = v[i:i + LOTE]; f = fichas([(t, c) for t, _, c in lote])
            y = torch.zeros(len(lote), len(temas)).cuda()
            for k, (_, es, _) in enumerate(lote): y[k, [ix[e] for e in es]] = 1
            with torch.autocast('cuda', dtype=torch.float16): l = m(*(x.cuda() for x in f))
            # Vale cualquiera de los temas anotados.
            falta = -torch.logsumexp(torch.log_softmax(l.float(), -1).masked_fill(y == 0, -1e9), -1)
            w = (y * peso).sum(-1) / y.sum(-1); perdida = (falta * w).sum() / w.sum()
            escala.scale(perdida).backward(); escala.unscale_(o); torch.nn.utils.clip_grad_norm_(m.parameters(), 1.)
            escala.step(o); escala.update(); o.zero_grad(); s.step(); suma += perdida.item() * len(lote)
    print(f'   {manera}, pérdida final {suma / len(v):.3f}')
    return m.eval()

escala = torch.amp.GradScaler('cuda')
IGUALES = [{'visita', 'dia', 'prueba', 'viene'}, {'catalogo', 'tipo'}, {'negociable', 'oferta'}, {'precio', 'disponible', 'interes'}, {'credito', 'contado'}, {'dato', 'tecnico'}, {'viaje', 'terminal'},
           {'mira', 'despues'}, {'aplaza', 'trabaja', 'despues'}, {'ubicacion', 'terminal'}, {'estado', 'dano'}, {'fotos', 'interior'}, {'consejo', 'tipo'}]
vale = lambda debia, dijo: debia == dijo or any(debia in g and dijo in g for g in IGUALES)

def pares(v, manera): return [(x['t'], x.get('antes', '') if MANERAS[manera][0] else '') for x in v]

def leer_con(m, v):
    p = []
    with torch.no_grad():
        for i in range(0, len(v), 64):
            p.append(torch.softmax(m(*(x.cuda() for x in fichas(v[i:i + 64]))).float(), -1).cpu().numpy())
    return np.concatenate(p)

def nota(p, v):
    ok = np.array([any(vale(e, temas[i]) for e in x['e']) for i, x in zip(p.argmax(1), v)]); c = p.max(1)
    return {'de': len(v), 'bien': int(ok.sum()), 'por_ciento': round(100 * float(ok.mean()), 1),
            'seguro': {str(u): {'bien': int((ok & (c >= u)).sum()), 'mal': int((~ok & (c >= u)).sum())} for u in (.5, .7, .8, .9)}}

EXAMENES = {'reales': examen, 'reales-dificiles': [x for x in examen if x['dificil'] and x['e'][0] != 'nada'], **ciegos}
# Lo que sacaría quien contesta siempre el mismo tema, sin leer: por debajo de esto una nota no vale nada.
sin_leer = {n: max(round(100 * float(np.mean([any(vale(e, t) for e in x['e']) for x in v])), 1) for t in temas) for n, v in EXAMENES.items()}
print('sin leer:', sin_leer)'''),
(C, '''# Qué manera de estudiar conviene se decide aquí, partiendo en tres los mensajes de estudio: cada parte la contesta un modelo que no la vio. El examen no se toca.
def parte(x): return zlib.crc32(limpio(x['t']).encode()) % 3
apartados = {}
for manera in MANERAS:
    p = np.zeros((len(estudio), len(temas)))
    for k in range(3):
        t0 = time.time(); m = entrenar([x for x in estudio if parte(x) != k], 10 + k, manera)
        suyos = [i for i, x in enumerate(estudio) if parte(x) == k]
        p[suyos] = leer_con(m, pares([estudio[i] for i in suyos], manera)); del m; torch.cuda.empty_cache()
    apartados[manera] = p; print(manera, nota(p, estudio), round(time.time() - t0), 's')
mejor = max(MANERAS, key=lambda n: nota(apartados[n], estudio)['bien'])
print('se estudia', mejor)'''),
(C, '''# Ahora sí: con todos los mensajes de estudio, tres veces para no creerle a la suerte, y recién entonces el examen.
# Se examinan la elegida y la de antes («suelto»), para saber cuánto cambió de verdad.
notas, elegido = [], None
for manera in dict.fromkeys((mejor, 'suelto')):
    for semilla in SEMILLAS:
        m = entrenar(estudio, semilla, manera)
        r = {n: nota(leer_con(m, pares(v, manera)), v) for n, v in EXAMENES.items()}
        notas.append({'manera': manera, 'semilla': semilla, 'notas': r}); print(manera, semilla, {n: x['por_ciento'] for n, x in r.items()})
        # Se guarda siempre el de la primera semilla, no el que mejor salió en el examen.
        if elegido is None: elegido = m.cpu()
        del m; torch.cuda.empty_cache()
    print('==', manera, {n: round(float(np.mean([x['notas'][n]['por_ciento'] for x in notas if x['manera'] == manera])), 1) for n in EXAMENES})'''),
(C, '''from onnxruntime.quantization import QuantType, quantize_dynamic
import onnxruntime as ort
entra = fichas([('tiene el sail', ''), ('dónde están ubicados?', '¿Cuál te gusta más?')])
eje = {0: 'n', 1: 'largo'}
torch.onnx.export(elegido.float(), entra, 'entero.onnx', input_names=['input_ids', 'attention_mask', 'suyo'], output_names=['temas'], dynamic_axes={'input_ids': eje, 'attention_mask': eje, 'suyo': eje, 'temas': {0: 'n'}}, opset_version=17, dynamo=False)
# «reduce_range»: el procesador de la PC no tiene VNNI, y sin esto los 8 bits se desbordan.
quantize_dynamic('entero.onnx', 'entender.onnx', weight_type=QuantType.QInt8, per_channel=True, reduce_range=True)

def con_onnx(ruta, v):
    s, p = ort.InferenceSession(ruta, providers=['CPUExecutionProvider']), []
    for t in v:   # De uno en uno, como en la PC.
        l = s.run(None, {n: x.numpy() for n, x in zip(('input_ids', 'attention_mask', 'suyo'), fichas([t]))})[0]
        e = np.exp(l - l.max(-1, keepdims=True)); p.append(e / e.sum(-1, keepdims=True))
    return np.concatenate(p)

exportado = {r: {n: nota(con_onnx(r, pares(v, mejor)), v) for n, v in EXAMENES.items()} for r in ('entero.onnx', 'entender.onnx')}
for r, x in exportado.items(): print(r, {n: y['por_ciento'] for n, y in x.items()})'''),
(C, '''tok.save_pretrained('fichas')
with zipfile.ZipFile('entender-listo.zip', 'w', zipfile.ZIP_DEFLATED) as s:
    s.write('entender.onnx'); s.write('fichas/tokenizer.json', 'tokenizer.json')
    s.writestr('temas.json', json.dumps(temas, ensure_ascii=False))
    # Lo que contestó de cada mensaje de estudio sin haberlo visto, solo en números: para decidir en la PC cómo se une a la red de siempre.
    s.writestr('apartados.json', json.dumps({n: np.round(p, 4).tolist() for n, p in apartados.items()}))
    s.writestr('notas.json', json.dumps({'modelo': MODELO, 'manera': mejor, 'vueltas': VUELTAS, 'estudio': len(estudio), 'apartados': {n: nota(p, estudio) for n, p in apartados.items()}, 'sin_leer': sin_leer, 'entrenamientos': notas, 'exportado': exportado}, ensure_ascii=False, indent=1))
files.download('entender-listo.zip')'''),
]
for tipo, t in CELDAS:
    if tipo == C:
        ast.parse('\n'.join(l for l in t.splitlines() if not l.startswith('!')))
celda = lambda n, tipo, t: {'cell_type': tipo, 'id': f'c{n}', 'metadata': {}, 'source': t.splitlines(True), **({'execution_count': None, 'outputs': []} if tipo == C else {})}
nb = {'cells': [celda(n, *c) for n, c in enumerate(CELDAS)], 'metadata': {'accelerator': 'GPU', 'colab': {'gpuType': 'T4'}, 'kernelspec': {'name': 'python3', 'display_name': 'Python 3'}}, 'nbformat': 4, 'nbformat_minor': 5}
with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'entender.ipynb'), 'w', encoding='utf-8', newline='\n') as f:
    json.dump(nb, f, ensure_ascii=False, indent=1); f.write('\n')
