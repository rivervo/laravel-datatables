//! The DataTables configuration section: `config/datatables.php` in the PHP package.

use laravel::config::Section;

/// A list of columns, or every column: the `'*'` or array values of `datatables.columns.escape`
/// and `datatables.columns.whitelist`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ColumnList {
    /// `'*'`: every column.
    All,
    /// Only these columns.
    Only(Vec<String>),
}

impl ColumnList {
    /// Whether the list holds `column`.
    pub fn contains(&self, column: &str) -> bool {
        match self {
            Self::All => true,
            Self::Only(columns) => columns.iter().any(|name| name == column),
        }
    }
}

/// The search options: `datatables.search`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchConfig {
    /// Enclose the keyword in wildcards, `column LIKE "%keyword%"`. `search.smart`.
    pub smart: bool,
    /// Split the global keyword on spaces and search for every term. `search.multi_term`.
    pub multi_term: bool,
    /// Search in lower case, `LOWER(column) LIKE LOWER(keyword)`. `search.case_insensitive`.
    pub case_insensitive: bool,
    /// Put `%` between every character of the keyword, `column LIKE "%k%e%y%"`.
    /// `search.use_wildcards`.
    pub use_wildcards: bool,
    /// Search for values that start with the keyword, `column LIKE "keyword%"`.
    /// `search.starts_with`.
    pub starts_with: bool,
}

impl Default for SearchConfig {
    fn default() -> Self {
        Self {
            smart: true,
            multi_term: true,
            case_insensitive: true,
            use_wildcards: false,
            starts_with: false,
        }
    }
}

/// The default column lists: `datatables.columns`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnsConfig {
    /// Columns removed from the response. `columns.excess`.
    pub excess: Vec<String>,
    /// Columns whose HTML is escaped. `columns.escape`.
    pub escape: ColumnList,
    /// Columns allowed to hold HTML. `columns.raw`.
    pub raw: Vec<String>,
    /// Columns that can't be searched or sorted. `columns.blacklist`.
    pub blacklist: Vec<String>,
    /// Columns that alone can be searched or sorted. `columns.whitelist`.
    pub whitelist: ColumnList,
}

impl Default for ColumnsConfig {
    fn default() -> Self {
        Self {
            excess: vec!["rn".to_owned(), "row_num".to_owned()],
            escape: ColumnList::All,
            raw: vec!["action".to_owned()],
            blacklist: vec!["password".to_owned(), "remember_token".to_owned()],
            whitelist: ColumnList::All,
        }
    }
}

/// The JSON response's headers and options: `datatables.json`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct JsonConfig {
    /// Headers added to the response. `json.header`.
    pub header: Vec<(String, String)>,
    /// PHP `json_encode` flags. Only `JSON_PRETTY_PRINT` (`128`) changes the output: the
    /// response never escapes slashes or Unicode, as with `JSON_UNESCAPED_SLASHES` and
    /// `JSON_UNESCAPED_UNICODE`. `json.options`.
    pub options: u32,
}

/// PHP's `JSON_PRETTY_PRINT` flag, for [`JsonConfig::options`].
pub const JSON_PRETTY_PRINT: u32 = 128;

/// The DataTables settings, read like `config/datatables.php`. Change a field in your
/// application's `with_config` callback:
///
/// ```ignore
/// use laravel_datatables::DataTablesConfig;
///
/// Application::configure()
///     .with_config(|config, _| {
///         let datatables = config.section_mut::<DataTablesConfig>();
///         datatables.search.case_insensitive = false;
///         datatables.max_length = Some(100);
///     })
/// ```
#[derive(Debug, Clone, Section)]
pub struct DataTablesConfig {
    /// The search options. `datatables.search`.
    #[section(default = SearchConfig::default())]
    pub search: SearchConfig,

    /// The name of the row index column that `add_index_column` adds. `datatables.index_column`.
    #[section(default = "DT_RowIndex")]
    pub index_column: String,

    /// The most records a page may hold. A request asking for more, or for every record with a
    /// length of `-1`, gets this many. `None` allows any length. `datatables.max_length`.
    pub max_length: Option<u64>,

    /// The message shown when an error occurs: `None` shows the error's message when debug mode
    /// is on and fails otherwise, `throw` always fails, and any other text is shown as it is.
    /// `datatables.error`, from `DATATABLES_ERROR`.
    #[env("DATATABLES_ERROR")]
    pub error: Option<String>,

    /// The default column lists. `datatables.columns`.
    #[section(default = ColumnsConfig::default())]
    pub columns: ColumnsConfig,

    /// The JSON response's headers and options. `datatables.json`.
    #[section(default = JsonConfig::default())]
    pub json: JsonConfig,
}

/// The section of the application handling the current request, job, or command, or the
/// defaults when the provider isn't registered or no application is running.
pub(crate) fn current() -> DataTablesConfig {
    if laravel::context::Context::current().is_none() {
        return DataTablesConfig::default();
    }

    laravel::config().get::<DataTablesConfig>().cloned().unwrap_or_default()
}

/// Whether the application runs in debug mode, PHP's `app.debug`.
pub(crate) fn debugging() -> bool {
    laravel::context::Context::current().is_some() && laravel::config().app.debug
}
