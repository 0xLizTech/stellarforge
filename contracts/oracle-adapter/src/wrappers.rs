//! External oracle wrappers (Reflector, Pyth) and median aggregator per ADR-005 (#280, #281, #282).

use crate::{Asset, PriceData};
use soroban_sdk::{contractclient, contracttype, Address, BytesN, Env, Vec};

/// Maximum number of SEP-40 oracle feeds accepted by [`MedianAggregator`].
pub const MAX_AGGREGATOR_FEEDS: u32 = 5;

const BPS_DENOMINATOR: i128 = 10_000;

/// SEP-40 compatible read-only client interface (matches Reflector and `oracle-adapter`).
#[contractclient(name = "Sep40FeedClient")]
pub trait Sep40FeedInterface {
    fn lastprice(env: Env, asset: Asset) -> Option<PriceData>;
    fn price(env: Env, asset: Asset, timestamp: u64) -> Option<PriceData>;
}

/// Read-through wrapper for Reflector SEP-40 oracle contracts (#280).
pub struct ReflectorWrapper;

impl ReflectorWrapper {
    /// Reads the latest SEP-40 [`PriceData`] for `asset` from a Reflector oracle contract.
    pub fn lastprice(env: &Env, reflector_id: &Address, asset: &Asset) -> Option<PriceData> {
        Sep40FeedClient::new(env, reflector_id).lastprice(asset)
    }

    /// Reads historical SEP-40 [`PriceData`] for `asset` at `timestamp` from a Reflector oracle.
    pub fn price(
        env: &Env,
        reflector_id: &Address,
        asset: &Asset,
        timestamp: u64,
    ) -> Option<PriceData> {
        Sep40FeedClient::new(env, reflector_id).price(asset, &timestamp)
    }
}

/// Pyth price payload including confidence interval and publish timestamp (#281).
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PythPrice {
    pub price: i64,
    pub conf: u64,
    pub expo: i32,
    pub publish_time: u64,
}

/// Client interface for a Pyth price feed contract on Soroban.
#[contractclient(name = "PythFeedClient")]
pub trait PythFeedInterface {
    fn get_price_unsafe(env: Env, feed_id: BytesN<32>) -> Option<PythPrice>;
}

/// Wrapper translating Pyth prices with confidence-interval checks into SEP-40 [`PriceData`] (#281).
pub struct PythWrapper;

impl PythWrapper {
    /// Reads a Pyth price feed and rejects readings that are non-positive or whose
    /// confidence interval exceeds `max_conf_bps` basis points of `price`.
    pub fn lastprice_checked(
        env: &Env,
        pyth_id: &Address,
        feed_id: &BytesN<32>,
        max_conf_bps: u32,
    ) -> Option<PriceData> {
        let p = PythFeedClient::new(env, pyth_id).get_price_unsafe(feed_id)?;
        if p.price <= 0 {
            return None;
        }
        let price = i128::from(p.price);
        let conf = i128::from(p.conf);
        let max_conf_num = price.checked_mul(i128::from(max_conf_bps))?;
        let conf_scaled = conf.checked_mul(BPS_DENOMINATOR)?;
        if conf_scaled > max_conf_num {
            return None;
        }
        Some(PriceData {
            price,
            timestamp: p.publish_time,
        })
    }
}

/// Median aggregator over up to [`MAX_AGGREGATOR_FEEDS`] (5) SEP-40 oracle feeds (#282).
pub struct MedianAggregator;

impl MedianAggregator {
    /// Queries up to 5 SEP-40 feeds for `asset`, ignores stale or missing feeds
    /// (older than `max_age_secs`), and returns the median price.
    pub fn median_price(
        env: &Env,
        feeds: &Vec<Address>,
        asset: &Asset,
        max_age_secs: u64,
    ) -> Option<PriceData> {
        if feeds.is_empty() || feeds.len() > MAX_AGGREGATOR_FEEDS {
            return None;
        }

        let now = env.ledger().timestamp();
        let mut prices = [0i128; MAX_AGGREGATOR_FEEDS as usize];
        let mut count: usize = 0;
        let mut latest_ts: u64 = 0;

        for feed in feeds.iter() {
            if let Some(pd) = Sep40FeedClient::new(env, &feed).lastprice(asset) {
                if pd.price <= 0 {
                    continue;
                }
                if now.saturating_sub(pd.timestamp) > max_age_secs {
                    continue;
                }
                prices[count] = pd.price;
                count += 1;
                if pd.timestamp > latest_ts {
                    latest_ts = pd.timestamp;
                }
            }
        }

        if count == 0 {
            return None;
        }

        // Insertion sort over <= 5 elements (no_std, zero heap allocation).
        for i in 1..count {
            let key = prices[i];
            let mut j = i;
            while j > 0 && prices[j - 1] > key {
                prices[j] = prices[j - 1];
                j -= 1;
            }
            prices[j] = key;
        }

        let median = if count % 2 == 1 {
            prices[count / 2]
        } else {
            let a = prices[count / 2 - 1];
            let b = prices[count / 2];
            a + (b - a) / 2
        };

        Some(PriceData {
            price: median,
            timestamp: latest_ts,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use soroban_sdk::{contract, contractimpl, symbol_short, testutils::Ledger, BytesN, Env};

    #[contract]
    struct MockSep40Oracle;

    #[contractimpl]
    impl MockSep40Oracle {
        pub fn set_price(env: Env, price: i128, timestamp: u64) {
            env.storage()
                .instance()
                .set(&symbol_short!("P"), &PriceData { price, timestamp });
        }

        pub fn lastprice(env: Env, _asset: Asset) -> Option<PriceData> {
            env.storage().instance().get(&symbol_short!("P"))
        }

        pub fn price(env: Env, _asset: Asset, _timestamp: u64) -> Option<PriceData> {
            env.storage().instance().get(&symbol_short!("P"))
        }
    }

    #[contract]
    struct MockPythOracle;

    #[contractimpl]
    impl MockPythOracle {
        pub fn set_pyth(env: Env, price: i64, conf: u64, expo: i32, publish_time: u64) {
            env.storage().instance().set(
                &symbol_short!("PYTH"),
                &PythPrice {
                    price,
                    conf,
                    expo,
                    publish_time,
                },
            );
        }

        pub fn get_price_unsafe(env: Env, _feed_id: BytesN<32>) -> Option<PythPrice> {
            env.storage().instance().get(&symbol_short!("PYTH"))
        }
    }

    /// #280: Reflector read-through wrapper returns mock SEP-40 price.
    #[test]
    fn test_reflector_wrapper_returns_mock_price() {
        let env = Env::default();
        let reflector_id = env.register(MockSep40Oracle, ());
        let mock = MockSep40OracleClient::new(&env, &reflector_id);
        mock.set_price(&123_450_000, &1_700_000_000);

        let asset = Asset::Other(symbol_short!("XLM"));
        let lp = ReflectorWrapper::lastprice(&env, &reflector_id, &asset).unwrap();
        assert_eq!(lp.price, 123_450_000);
        assert_eq!(lp.timestamp, 1_700_000_000);

        let hist = ReflectorWrapper::price(&env, &reflector_id, &asset, 1_700_000_000).unwrap();
        assert_eq!(hist.price, 123_450_000);
    }

    /// #281: Pyth wrapper accepts tight confidence intervals and rejects wide ones.
    #[test]
    fn test_pyth_wrapper_handles_confidence_intervals() {
        let env = Env::default();
        let pyth_id = env.register(MockPythOracle, ());
        let mock = MockPythOracleClient::new(&env, &pyth_id);
        let feed_id = BytesN::from_array(&env, &[1u8; 32]);

        // 0.5% confidence (50 bps) within 100 bps limit -> accepted.
        mock.set_pyth(&100_000, &500, &-5, &1_700_000_100);
        let ok = PythWrapper::lastprice_checked(&env, &pyth_id, &feed_id, 100).unwrap();
        assert_eq!(ok.price, 100_000);
        assert_eq!(ok.timestamp, 1_700_000_100);

        // 5% confidence (500 bps) exceeds 100 bps limit -> rejected.
        mock.set_pyth(&100_000, &5_000, &-5, &1_700_000_200);
        assert!(PythWrapper::lastprice_checked(&env, &pyth_id, &feed_id, 100).is_none());
    }

    /// #282: Median aggregator over 5 feeds ignores extreme outlier and stale feeds.
    #[test]
    fn test_median_aggregator_ignores_outlier_and_stale_feeds() {
        let env = Env::default();
        env.ledger().with_mut(|l| l.timestamp = 2_000);

        let asset = Asset::Other(symbol_short!("USD"));
        let mut feeds = Vec::new(&env);

        // 4 fresh feeds (including 1 extreme outlier at 999_999) + 1 stale feed.
        let values = [
            (100i128, 1_990u64),
            (102, 1_995),
            (104, 1_998),
            (999_999, 1_999), // extreme outlier
            (50, 1_000),      // stale (> 60s old)
        ];

        for (price, ts) in values {
            let id = env.register(MockSep40Oracle, ());
            MockSep40OracleClient::new(&env, &id).set_price(&price, &ts);
            feeds.push_back(id);
        }

        // Valid fresh prices sorted: [100, 102, 104, 999_999] -> median = (102 + 104) / 2 = 103.
        let med = MedianAggregator::median_price(&env, &feeds, &asset, 60).unwrap();
        assert_eq!(med.price, 103);
        assert_eq!(med.timestamp, 1_999);
    }
}
