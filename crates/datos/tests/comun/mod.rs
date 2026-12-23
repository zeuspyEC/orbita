//! Base nueva por prueba. Sin ORBITA_PG_PRUEBAS falla a propósito.

use orbita_datos::{migrar, sqlx};
use sqlx::postgres::PgPoolOptions;
use sqlx::{AssertSqlSafe, PgPool};

/// SQL escrito en estas pruebas, sin datos de fuera.
pub async fn sql(b: &PgPool, texto: impl Into<String>) -> sqlx::Result<()> {
    sqlx::raw_sql(AssertSqlSafe(texto.into())).execute(b).await.map(|_| ())
}

pub async fn base(nombre: &str) -> PgPool {
    let url = std::env::var("ORBITA_PG_PRUEBAS").expect("usa pruebas.sh: levanta un PostgreSQL temporal");
    let raiz = PgPool::connect(&format!("{url}/postgres")).await.unwrap();
    sql(&raiz, format!("CREATE DATABASE {nombre}")).await.unwrap();
    let b = PgPoolOptions::new().max_connections(8).connect(&format!("{url}/{nombre}")).await.unwrap();
    migrar(&b).await.unwrap();
    b
}
