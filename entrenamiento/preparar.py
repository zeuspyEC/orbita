"""Deja lo que devolvió Colab como lo lee Órbita: solo las palabras que se usan en español y sin librerías de Python.
Uso: uv run --with onnx --with numpy python preparar.py entender-listo.zip CARPETA   (la carpeta es privada: el modelo aprendió de chats reales)"""
import json, os, sys, zipfile
import onnx
from onnx import numpy_helper as nh

z, d = zipfile.ZipFile(sys.argv[1]), sys.argv[2]
r = os.path.abspath(d)
while r != os.path.dirname(r):
    if os.path.exists(os.path.join(r, '.git')): sys.exit('La carpeta no puede estar dentro de un repositorio')
    r = os.path.dirname(r)
v = json.loads(z.read('tokenizer.json'))['model']['vocab']
# Todo lo que puede salir de un texto en minúsculas con letras latinas. Quitar el resto no cambia cómo se parte ninguno de esos textos.
latina = lambda c: c == '▁' or ord(c) < 0x250 or not c.isalpha()
sirve = lambda p: p == p.lower() and all(latina(c) for c in p) and not any(c in p for c in '\t\n\r')
quedan = [i for i, (p, _) in enumerate(v) if i < 4 or sirve(p)]
m = onnx.load_from_string(z.read('entender.onnx'))
tablas = [t for t in m.graph.initializer if len(t.dims) == 2 and t.dims[0] >= len(v)]
assert len(tablas) == 1, [(t.name, list(t.dims)) for t in tablas]
t = tablas[0]; t.CopyFrom(nh.from_array(nh.to_array(t)[quedan], t.name))
os.makedirs(d, exist_ok=True)
onnx.save(m, os.path.join(d, 'entender.onnx'))
def escribe(n, l):
    with open(os.path.join(d, n), 'w', encoding='utf-8', newline='\n') as f: f.write('\n'.join(l) + '\n')
escribe('piezas.txt', [f'{v[i][0]}\t{v[i][1]}' for i in quedan])
escribe('temas.txt', json.loads(z.read('temas.json')))
for n in ('notas.json', 'apartados.json'):
    if n in z.namelist():
        with open(os.path.join(d, n), 'wb') as f: f.write(z.read(n))
print(len(v), 'piezas, quedan', len(quedan), '·', os.path.getsize(os.path.join(d, 'entender.onnx')) >> 20, 'MB')
