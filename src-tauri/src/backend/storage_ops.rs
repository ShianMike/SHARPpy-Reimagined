//! Storage operations clear each cache through its owner, preserving active-file leases.

use crate::backend::map_ops::context;
use crate::backend::router::Router;
use crate::backend::sounding_ops::{invalid, rejected};
use crate::dto::storage::{CacheClearResult, StorageUsage, CACHE_KEYS};
use crate::error::BackendError;
use serde_json::json;
use std::time::Duration;

impl Router {
    pub async fn storage_usage(&self) -> Result<StorageUsage, BackendError> {
        let context = context("get_storage_usage", "cached weather data");
        let result: StorageUsage = self
            .call(
                &context,
                "storage.usage",
                json!({}),
                Duration::from_secs(60),
            )
            .await?;
        result
            .validate()
            .map_err(|reason| rejected(&context, "storage.usage", reason))?;
        Ok(result)
    }

    pub async fn clear_cache(&self, cache: &str) -> Result<CacheClearResult, BackendError> {
        let context = context("clear_cache", "cached weather data");
        if cache != "all" && !CACHE_KEYS.contains(&cache) {
            return Err(invalid(
                &context,
                "cache must be models, maps, outlooks, radar, satellite, observations, alerts or all",
            ));
        }
        let result: CacheClearResult = self
            .call(
                &context,
                "storage.clear",
                json!({"cache": cache}),
                Duration::from_secs(120),
            )
            .await?;
        result
            .validate()
            .map_err(|reason| rejected(&context, "storage.clear", reason))?;
        if matches!(cache, "radar" | "all") {
            self.velocity_inventory.clear();
            sharpmod_weather::radar_provider::clear();
            sharpmod_weather::radar_time::clear_cache();
        }
        if matches!(cache, "outlooks" | "all") {
            sharpmod_weather::spc_outlook::client().clear();
            sharpmod_weather::wpc_outlook::client().clear();
            sharpmod_weather::wpc_winter_outlook::client().clear();
        }
        if matches!(cache, "observations" | "all") {
            sharpmod_weather::reports::clear_cache();
        }
        Ok(result)
    }
}
