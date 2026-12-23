#!/usr/bin/env bash
# Construye y firma la aplicación del teléfono. No usa librerías: solo Java y las herramientas de Android.
#   ORBITA_ANDROID   carpeta con el JDK (jdk-*) y el SDK (sdk/build-tools/34.0.0 y sdk/platforms/android-34)
#   ORBITA_MOVIL     carpeta privada. Lleva config.json, {"url": "http://la-pc-en-la-red-privada"}, y ahí queda la firma
#   ORBITA_ENTREGA   si se pone, deja ahí la aplicación para que la PC la ofrezca al teléfono (la carpeta «movil» de los datos)
# La firma se crea la primera vez y hay que guardarla: sin ella, Android no deja actualizar la aplicación, solo reinstalarla.
# Para que un teléfono se actualice hay que subir `versionCode` en AndroidManifest.xml.
set -euo pipefail
cd "$(dirname "$0")"
H="${ORBITA_ANDROID:?Falta ORBITA_ANDROID}"
P="${ORBITA_MOVIL:?Falta ORBITA_MOVIL}"
[[ -f "$P/config.json" ]] || { echo "Falta $P/config.json" >&2; exit 1; }
JAVA_HOME="$(ls -d "$H"/jdk-* | head -1)"
export JAVA_HOME PATH="$JAVA_HOME/bin:$PATH" JAVA_TOOL_OPTIONS="-Xmx384m -XX:+UseSerialGC"
BT="$H/sdk/build-tools/34.0.0"
JAR="$(cygpath -m "$H/sdk/platforms/android-34/android.jar")"
VERSION="$(sed -n 's/.*android:versionCode="\([0-9]*\)".*/\1/p' AndroidManifest.xml)"

# Todo lo intermedio va en una carpeta suya, que se borra al terminar.
O="$P/obra"
trap 'rm -rf "$O"' EXIT
rm -rf "$O"
mkdir -p "$O/clases" "$O/dex" "$O/gen" "$O/assets" "$O/res"
W="$(cygpath -m "$O")"
cp "$P/config.json" "$O/assets/"
cp -r res/. "$O/res/"
mkdir -p "$O/res/xml"
# Sin https, solo con la PC.
SITIO="$(python -c 'import json,sys,urllib.parse as u; print(u.urlparse(json.load(open(sys.argv[1]))["url"]).hostname)' "$(cygpath -m "$P/config.json")" | tr -d '\r')"
cat > "$O/res/xml/red.xml" <<X
<?xml version="1.0" encoding="utf-8"?>
<network-security-config>
    <base-config cleartextTrafficPermitted="false" />
    <domain-config cleartextTrafficPermitted="true"><domain includeSubdomains="false">$SITIO</domain></domain-config>
</network-security-config>
X

"$BT/aapt2.exe" compile --dir "$W/res" -o "$W/res.zip"
"$BT/aapt2.exe" link -o "$W/base.apk" -I "$JAR" --manifest AndroidManifest.xml -A "$W/assets" --java "$W/gen" "$W/res.zip"
find java "$O/gen" -name '*.java' | while read -r f; do cygpath -m "$f"; done > "$O/fuentes.txt"
javac -encoding UTF-8 --release 11 -Xlint:all -Xlint:-options -cp "$JAR" -d "$W/clases" "@$W/fuentes.txt"
(cd "$O/clases" && jar cf "$W/clases.jar" .)
"$BT/d8.bat" --release --min-api 26 --lib "$JAR" --output "$W/dex" "$W/clases.jar"
python -c 'import sys,zipfile; zipfile.ZipFile(sys.argv[1],"a",zipfile.ZIP_DEFLATED).write(sys.argv[2],"classes.dex")' "$W/base.apk" "$W/dex/classes.dex"
"$BT/zipalign.exe" -f 4 "$W/base.apk" "$W/alineada.apk"

if [[ ! -f "$P/firma.p12" ]]; then
  python -c 'import secrets; print(secrets.token_urlsafe(24), end="")' > "$P/firma.clave"
  keytool -genkeypair -keystore "$(cygpath -m "$P/firma.p12")" -storetype PKCS12 -storepass:file "$(cygpath -m "$P/firma.clave")" -alias orbita -keyalg RSA -keysize 3072 -validity 12000 -dname "CN=Orbita"
  echo "Firma nueva en $P: guárdala con tus copias"
fi
SALE="$P/Orbita-$VERSION.apk"
"$BT/apksigner.bat" sign --ks "$(cygpath -m "$P/firma.p12")" --ks-type PKCS12 --ks-pass "file:$(cygpath -m "$P/firma.clave")" --ks-key-alias orbita --out "$(cygpath -m "$SALE")" "$W/alineada.apk"
"$BT/apksigner.bat" verify --verbose "$(cygpath -m "$SALE")" | grep -E "^Verif" | head -4
echo "versión $VERSION · $(stat -c %s "$SALE") bytes"
if [[ -n "${ORBITA_ENTREGA:-}" ]]; then
  mkdir -p "$ORBITA_ENTREGA"
  cp "$SALE" "$ORBITA_ENTREGA/"
  echo "lista para el teléfono"
fi
