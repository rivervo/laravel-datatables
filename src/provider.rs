//! The service provider: `DataTablesServiceProvider` in the PHP package.

use laravel::config::{Config, Env};
use laravel::foundation::ServiceProvider;

/// Registers the [`DataTablesConfig`](crate::DataTablesConfig) section with its defaults, like
/// the PHP package's `config/datatables.php`:
///
/// ```ignore
/// use laravel_datatables::DataTablesServiceProvider;
///
/// Application::configure()
///     .with_providers(|providers| {
///         providers.add(DataTablesServiceProvider);
///     })
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct DataTablesServiceProvider;

impl ServiceProvider for DataTablesServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }
}
