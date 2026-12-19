use thiserror::Error;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Error)]
pub enum Error {
    #[error("папка не найдена: {0}")]
    FolderNotFound(String),

    #[error("не удалось прочитать папку: {0}")]
    Io(#[from] std::io::Error),

    #[error("ошибка базы данных: {0}")]
    Db(#[from] rusqlite::Error),

    #[error("внутренняя ошибка: {0}")]
    Internal(String),
}
