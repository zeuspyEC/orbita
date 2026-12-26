//! Persistencia del núcleo en PostgreSQL.

pub mod al_dia;
pub mod aprender;
pub mod archivos;
pub mod atencion;
pub mod avisos;
pub mod bandeja;
pub mod campanas;
pub mod casos;
pub mod catalogo;
pub mod cerebro;
pub mod citas;
pub mod conexiones;
pub mod contactos;
pub mod envios;
pub mod etiquetas;
pub mod faltas;
pub mod fichas;
pub mod flujos;
pub mod frases;
pub mod grupos;
pub mod listas;
pub mod mensajes;
pub mod marcas;
pub mod prueba;
pub mod temporales;
pub mod pedidos;
pub mod pendientes;
pub mod punto;
pub mod respaldo;
pub mod respuestas;
pub mod seguimiento;
pub mod tratos;
pub mod sesiones;
pub mod tareas;
pub mod vinculacion;
pub mod voz;

pub use sqlx;
use sqlx::PgPool;
use sqlx::migrate::{MigrateError, Migrator};

/// Las migraciones viajan dentro del ejecutable.
pub static MIGRACIONES: Migrator = sqlx::migrate!("../../migraciones");

pub async fn migrar(base: &PgPool) -> Result<(), MigrateError> {
    MIGRACIONES.run(base).await
}

/// `false` si le faltan tablas o columnas a la base: hay que ejecutar «migrar» antes de usarla.
pub async fn al_dia(base: &PgPool) -> sqlx::Result<bool> {
    let hay: bool = sqlx::query_scalar("SELECT to_regclass('public._sqlx_migrations') IS NOT NULL").fetch_one(base).await?;
    if !hay {
        return Ok(false);
    }
    let version: Option<i64> =
        sqlx::query_scalar("SELECT max(version) FROM _sqlx_migrations WHERE success").fetch_one(base).await?;
    Ok(version == MIGRACIONES.iter().map(|m| m.version).max())
}

/// Deshace hasta dejar aplicada la versión indicada (0 = ninguna). Borra datos: exige copia previa.
pub async fn deshacer_hasta(base: &PgPool, version: i64) -> Result<(), MigrateError> {
    MIGRACIONES.undo(base, version).await
}
