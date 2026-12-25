//! Qué se saca de las charlas para estudiar: `bash pruebas.sh`. Solo datos inventados.

mod comun;

use orbita_datos::aprender;

#[tokio::test]
async fn solo_se_estudia_lo_dicho_de_verdad_con_un_cliente() {
    let b = comun::base("para_estudiar").await;
    comun::sql(
        &b,
        "INSERT INTO empresas (nombre) VALUES ('A');
         INSERT INTO usuarios (empresa_id, nombre, correo, clave_hash, rol) VALUES (1, 'Dueño', 'a@prueba', 'x', 'dueno');
         INSERT INTO conexiones (empresa_id, canal, nombre) VALUES (1, 'whatsapp', 'a');
         INSERT INTO conversaciones (empresa_id, conexion_id, id_externo, tipo, de_prueba) VALUES
           (1, 1, 'x@lid', 'individual', false), (1, 1, 'g@g.us', 'grupo', false), (1, 1, 'p@lid', 'individual', true);
         INSERT INTO mensajes (empresa_id, conversacion_id, id_externo, propio, origen, tipo, texto, enviado_en, automatico, enviado_por)
         SELECT 1, c, id, propio, 'en_vivo', tipo, texto, to_timestamp(n), sola, por FROM (VALUES
           (1, 'a', false, 'texto', 'sigue en venta?', 100, false, NULL::bigint),
           (1, 'b', true, 'texto', 'sí, venga nomás', 200, false, NULL),
           (1, 'c', true, 'texto', 'escrito en la pantalla', 300, false, 1),
           (1, 'd', true, 'texto', 'lo dijo sola', 400, true, NULL),
           (1, 'e', false, 'audio', NULL, 500, false, NULL),
           (1, 'f', false, 'audio', NULL, 600, false, NULL),
           (1, 'g', false, 'imagen', 'una foto', 700, false, NULL),
           (2, 'h', false, 'texto', 'en un grupo', 800, false, NULL),
           (3, 'i', false, 'texto', 'en el chat de prueba', 900, false, NULL)) x (c, id, propio, tipo, texto, n, sola, por);
         INSERT INTO archivos (empresa_id, mensaje_id, oido, certeza) SELECT 1, id, 'se oyó ' || id_externo, CASE id_externo WHEN 'e' THEN 95 ELSE 40 END FROM mensajes WHERE tipo = 'audio'",
    )
    .await
    .unwrap();
    let v = aprender::para_estudiar(&b).await.unwrap();
    let dicho: Vec<_> = v.iter().map(|(_, propio, sola, aqui, t, n)| (t.as_str(), *propio, *sola, *aqui, *n)).collect();
    assert_eq!(
        dicho,
        [
            ("sigue en venta?", false, false, false, 100),
            ("sí, venga nomás", true, false, false, 200),
            ("escrito en la pantalla", true, false, true, 300),
            ("lo dijo sola", true, true, false, 400),
            ("se oyó e", false, false, false, 500),
        ],
        "ni grupos, ni el chat de prueba, ni un audio que se oyó mal"
    );
}
