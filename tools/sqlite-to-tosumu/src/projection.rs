use super::Result;
use rusqlite::Connection;
use tosumu_sql::Value;

struct Column {
    name: String,
    kind: &'static str,
}

pub struct Projection {
    table: String,
    columns: Vec<Column>,
}

impl Projection {
    pub fn read(db: &Connection, table: &str, legacy_sample: bool) -> Result<Self> {
        let ordinary: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_list WHERE schema='main' AND name=? AND type='table')",
            [table], |row| row.get(0),
        )?;
        if !ordinary {
            return Err(format!("expected an ordinary table in main: {table:?}").into());
        }
        let mut columns = Vec::new();
        if legacy_sample {
            for (name, kind) in [("id", "INTEGER"), ("label", "TEXT"), ("payload", "BLOB")] {
                columns.push(Column {
                    name: name.into(),
                    kind,
                });
            }
        } else {
            let mut stmt = db.prepare(
                "SELECT name,type,pk,hidden FROM pragma_table_xinfo(?, 'main') ORDER BY cid",
            )?;
            let mut rows = stmt.query([table])?;
            let mut key_count = 0;
            let mut first_is_key = false;
            while let Some(row) = rows.next()? {
                let name: String = row.get(0)?;
                let declared: String = row.get(1)?;
                let pk: i64 = row.get(2)?;
                if row.get::<_, i64>(3)? != 0 {
                    return Err("generated or hidden columns are unsupported".into());
                }
                let kind = match declared.trim().to_ascii_uppercase().as_str() {
                    "INTEGER" => "INTEGER",
                    "TEXT" => "TEXT",
                    name if name
                        .strip_prefix("NVARCHAR(")
                        .and_then(|s| s.strip_suffix(')'))
                        .is_some_and(|n| {
                            !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())
                        }) =>
                    {
                        "TEXT"
                    }
                    "BLOB" => "BLOB",
                    _ => return Err(format!("unsupported declared type {declared:?}").into()),
                };
                if pk > 0 {
                    key_count += 1;
                    first_is_key |= columns.is_empty() && kind == "INTEGER";
                }
                columns.push(Column { name, kind });
            }
            if key_count > 1 {
                return Err("composite primary keys are unsupported".into());
            }
            if !first_is_key {
                return Err("expected an INTEGER primary key in the first column".into());
            }
        }
        for name in std::iter::once(table).chain(columns.iter().map(|c| c.name.as_str())) {
            if name.is_empty()
                || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
                || name.as_bytes()[0].is_ascii_digit()
            {
                return Err(format!("unsupported identifier {name:?}").into());
            }
        }
        Ok(Self {
            table: table.into(),
            columns,
        })
    }

    pub fn select(&self) -> String {
        let names = self
            .columns
            .iter()
            .map(|c| format!("[{}]", c.name))
            .collect::<Vec<_>>()
            .join(",");
        format!("SELECT {names} FROM main.[{}]", self.table)
    }

    pub fn create(&self) -> String {
        let cols = self
            .columns
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let key = if i == 0 { " PRIMARY KEY" } else { "" };
                format!("{} {}{key}", c.name, c.kind)
            })
            .collect::<Vec<_>>()
            .join(",");
        format!("CREATE TABLE {} ({cols})", self.table)
    }

    pub fn insert(&self) -> String {
        let params = vec!["?"; self.columns.len()].join(",");
        format!("INSERT INTO {} VALUES ({params})", self.table)
    }

    pub fn lookup(&self) -> String {
        format!(
            "SELECT * FROM {} WHERE {} = ?",
            self.table, self.columns[0].name
        )
    }

    pub fn values(&self, row: &rusqlite::Row<'_>) -> Result<Vec<Value>> {
        use rusqlite::types::ValueRef;
        self.columns
            .iter()
            .enumerate()
            .map(|(i, col)| {
                Ok(match (col.kind, row.get_ref(i)?) {
                    ("INTEGER", ValueRef::Integer(n)) => Value::Integer(n),
                    ("TEXT", ValueRef::Text(s)) => Value::Text(std::str::from_utf8(s)?.into()),
                    ("BLOB", ValueRef::Blob(b)) => Value::Blob(b.into()),
                    _ => return Err(format!("{} requires a {} value", col.name, col.kind).into()),
                })
            })
            .collect()
    }
}
