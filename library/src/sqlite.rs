
// library/src/sqlite.rs
// 实现 sqlite 相关功能

use anyhow::Result;
use rusqlite::{Connection, params_from_iter};
use std::path::Path;

/// 按列定义重建 SQLite 表, 并使用参数绑定写入所有行.
pub fn write_table(
    db_path: &Path,
    table_name: &str,
    columns: &[String],
    rows: &[indexmap::IndexMap<String, String>],
) -> Result<()> {
    let connection = Connection::open(db_path)?;
    let table = quote_identifier(table_name);
    let quoted_columns: Vec<String> = columns.iter().map(|v| quote_identifier(v)).collect();
    let definitions = quoted_columns
        .iter()
        .map(|v| format!("{v} TEXT"))
        .collect::<Vec<_>>()
        .join(", ");
    connection.execute(&format!(crate::sql!("sqlite/drop_table.sql"), table = table), [])?;
    connection.execute(&format!(
        crate::sql!("sqlite/create_table.sql"), table = table, definitions = definitions,
    ), [])?;

    let placeholders = (1..=columns.len())
        .map(|i| format!("?{i}"))
        .collect::<Vec<_>>()
        .join(", ");
    let sql = format!(
        crate::sql!("sqlite/insert_row.sql"),
        table = table,
        columns = quoted_columns.join(", "),
        placeholders = placeholders,
    );

    let mut statement = connection.prepare(&sql)?;
    for row in rows {
        let values = columns
            .iter()
            .map(|column| row.get(column).cloned().unwrap_or_default());
        statement.execute(params_from_iter(values))?;
    }
    Ok(())
}

/// 使用双引号引用 SQLite 标识符, 并转义名称中的双引号.
fn quote_identifier(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\"\""))
}
