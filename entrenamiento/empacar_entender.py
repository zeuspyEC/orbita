"""Junta en un zip lo que el cuaderno `entender.ipynb` necesita. Lleva mensajes reales: es para el Colab del dueño y nunca entra al repositorio.
Uso: python empacar_entender.py CARPETA_PRIVADA SALIDA.zip   (CARPETA_PRIVADA tiene mensajes.json, examen.json, examen-ciego*.txt y, si hay, nuevos.json)
Cada mensaje lleva en «antes» lo último que se dijo en la charla: lo que escribió el negocio y, si el cliente siguió escribiendo, eso también."""
import collections, glob, json, os, re, sys, zipfile

sys.stdout.reconfigure(encoding='utf-8')
privada, salida = sys.argv[1:3]
aqui = os.path.dirname(os.path.abspath(__file__))
d = os.path.dirname(os.path.abspath(salida))
while True:
    if os.path.exists(os.path.join(d, '.git')):
        sys.exit('El zip no puede quedar dentro de un repositorio: lleva mensajes reales')
    if d == os.path.dirname(d):
        break
    d = os.path.dirname(d)
leer = lambda n: json.load(open(os.path.join(privada, n), encoding='utf-8'))
igual = lambda t: re.sub(r'\s+', ' ', t.strip().lower())
charlas = collections.defaultdict(set)
for m in leer('mensajes.json'):
    charlas[igual(m['t'])].add(m['chat'])
partes = {'estudio': [], 'examen': []}
for x in leer('examen.json'):
    c = charlas.get(igual(x['t']))
    # El mismo reparto de siempre. Si alguna de sus charlas es de examen, o no se sabe de cuál es, no se estudia.
    parte = 'estudio' if c and all(i % 3 for i in c) else 'examen'
    partes[parte].append({'t': x['t'], 'e': x['e'], 'dificil': bool(x.get('a')), 'antes': x.get('antes') or ''})
# Etiquetados después: solo de charlas de estudio, y nunca uno que ya esté.
hay = {igual(x['t']) for v in partes.values() for x in v}
if os.path.exists(os.path.join(privada, 'nuevos.json')):
    for x in leer('nuevos.json'):
        if x['chat'] % 3 and igual(x['t']) not in hay:
            hay.add(igual(x['t']))
            partes['estudio'].append({'t': x['t'], 'e': x['e'], 'dificil': False, 'antes': x.get('antes') or ''})
with zipfile.ZipFile(salida, 'w', zipfile.ZIP_DEFLATED) as z:
    for n in ('semillas.txt', 'lecciones.txt'):
        z.write(os.path.join(aqui, '..', 'crates', 'red', n), n)
    for n, v in partes.items():
        z.writestr(f'reales-{n}.json', json.dumps(v, ensure_ascii=False))
    ciegos = sorted(glob.glob(os.path.join(privada, 'examen-ciego*.txt')))
    for r in ciegos:
        z.write(r, os.path.basename(r))
print({n: len(v) for n, v in partes.items()}, len(ciegos), 'exámenes ciegos')
