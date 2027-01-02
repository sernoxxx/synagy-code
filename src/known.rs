//! Which server a key is for: people name their keys after it, some keys say it themselves, and often its address stands in
//! the same file.

use crate::safe::host;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde_json::Value;
use zeroize::Zeroizing;

/// How the keys of some begin. Not here: "sk-proj-" and such, because others took that over from OpenAI.
const OWNERS: [(&str, &str); 31] = [
    ("sk-ant-", "api.anthropic.com"),
    ("sk-or-", "openrouter.ai"),
    ("sk_live_", "api.stripe.com"),
    ("sk_test_", "api.stripe.com"),
    ("rk_live_", "api.stripe.com"),
    ("ghp_", "api.github.com"),
    ("gho_", "api.github.com"),
    (concat!("github", "_pat_"), "api.github.com"),
    ("glpat-", "gitlab.com"),
    ("hf_", "huggingface.co router.huggingface.co"),
    ("gsk_", "api.groq.com"),
    ("xai-", "api.x.ai"),
    ("pplx-", "api.perplexity.ai"),
    ("r8_", "api.replicate.com"),
    ("npm_", "registry.npmjs.org"),
    ("xoxb-", "slack.com"),
    ("xoxp-", "slack.com"),
    ("SG.", "api.sendgrid.com"),
    ("re_", "api.resend.com"),
    ("sbp_", "api.supabase.com"),
    ("tvly-", "api.tavily.com"),
    ("nvapi-", "integrate.api.nvidia.com"),
    ("csk-", "api.cerebras.ai"),
    ("jina_", "api.jina.ai r.jina.ai"),
    ("lin_api_", "api.linear.app"),
    ("ntn_", "api.notion.com"),
    ("figd_", "api.figma.com"),
    ("dop_v1_", "api.digitalocean.com"),
    ("tskey-api-", "api.tailscale.com"),
    ("pypi-", "upload.pypi.org"),
    ("dckr_pat_", "hub.docker.com"),
];

/// What stands in the name of a key, and where it goes. The longest one that fits counts.
const KNOWN: [(&str, &str); 149] = [
    // Models
    ("OPENCODE", "opencode.ai"),
    ("CLINE", "api.cline.bot"),
    ("FACTORY", "api.factory.ai"),
    ("OPENAI", "api.openai.com"),
    ("ANTHROPIC", "api.anthropic.com"),
    ("CLAUDE", "api.anthropic.com"),
    ("OPENROUTER", "openrouter.ai"),
    ("OPEN_ROUTER", "openrouter.ai"),
    ("GEMINI", "generativelanguage.googleapis.com"),
    ("GOOGLE_API", "generativelanguage.googleapis.com"),
    ("GOOGLE_AI", "generativelanguage.googleapis.com"),
    ("GOOGLE_GENERATIVE", "generativelanguage.googleapis.com"),
    ("MISTRAL", "api.mistral.ai"),
    ("CODESTRAL", "codestral.mistral.ai"),
    ("GROQ", "api.groq.com"),
    ("XAI", "api.x.ai"),
    ("GROK", "api.x.ai"),
    ("DEEPSEEK", "api.deepseek.com"),
    ("HUGGINGFACE", "huggingface.co router.huggingface.co"),
    ("HUGGING_FACE", "huggingface.co router.huggingface.co"),
    ("HF", "huggingface.co router.huggingface.co"),
    ("REPLICATE", "api.replicate.com"),
    ("PERPLEXITY", "api.perplexity.ai"),
    ("PPLX", "api.perplexity.ai"),
    ("COHERE", "api.cohere.com"),
    ("TOGETHER", "api.together.xyz api.together.ai"),
    ("FIREWORKS", "api.fireworks.ai"),
    ("CEREBRAS", "api.cerebras.ai"),
    ("SAMBANOVA", "api.sambanova.ai"),
    ("NVIDIA", "integrate.api.nvidia.com"),
    ("VOYAGE", "api.voyageai.com"),
    ("JINA", "api.jina.ai r.jina.ai"),
    ("MOONSHOT", "api.moonshot.ai"),
    ("KIMI", "api.moonshot.ai api.kimi.com"),
    ("KIMI_CODE", "api.kimi.com"),
    ("ZAI", "api.z.ai"),
    ("Z_AI", "api.z.ai"),
    ("DASHSCOPE", "dashscope.aliyuncs.com dashscope-intl.aliyuncs.com"),
    ("MINIMAX", "api.minimax.io"),
    ("INCEPTION", "api.inceptionlabs.ai"),
    ("LIQUID", "api.liquid.ai"),
    ("SUBQ", "api.subq.ai"),
    ("COMMANDCODE", "api.commandcode.ai"),
    ("COMMAND_CODE", "api.commandcode.ai"),
    ("LANGSMITH", "api.smith.langchain.com"),
    ("LANGCHAIN", "api.smith.langchain.com"),
    ("LANGFUSE", "cloud.langfuse.com"),
    // Voices, pictures, videos, things in 3D
    ("ELEVENLABS", "api.elevenlabs.io"),
    ("ELEVEN_LABS", "api.elevenlabs.io"),
    ("DEEPGRAM", "api.deepgram.com"),
    ("ASSEMBLYAI", "api.assemblyai.com"),
    ("CARTESIA", "api.cartesia.ai"),
    ("FAL", "fal.run queue.fal.run"),
    ("STABILITY", "api.stability.ai"),
    ("RUNWAY", "api.dev.runwayml.com"),
    ("LUMAAI", "api.lumalabs.ai"),
    ("HEYGEN", "api.heygen.com"),
    ("MESHY", "api.meshy.ai"),
    ("TRIPO", "api.tripo3d.ai"),
    ("UNSPLASH", "api.unsplash.com"),
    ("PEXELS", "api.pexels.com"),
    ("PIXABAY", "pixabay.com"),
    ("GIPHY", "api.giphy.com"),
    ("FREESOUND", "freesound.org"),
    // Searching and reading the web
    ("EXA", "api.exa.ai"),
    ("TAVILY", "api.tavily.com"),
    ("SERPAPI", "serpapi.com"),
    ("SERPER", "google.serper.dev"),
    ("BRAVE", "api.search.brave.com"),
    ("FIRECRAWL", "api.firecrawl.dev"),
    ("APIFY", "api.apify.com"),
    ("CONTEXT7", "context7.com"),
    // Code and where it runs
    ("GITHUB", "api.github.com"),
    ("GH_TOKEN", "api.github.com"),
    ("GITLAB", "gitlab.com"),
    ("BITBUCKET", "api.bitbucket.org"),
    ("CURSOR", "api.cursor.com"),
    ("NPM", "registry.npmjs.org"),
    ("PYPI", "upload.pypi.org"),
    ("CARGO_REGISTRY", "crates.io"),
    ("DOCKERHUB", "hub.docker.com"),
    ("VERCEL", "api.vercel.com"),
    ("NETLIFY", "api.netlify.com"),
    ("CLOUDFLARE", "api.cloudflare.com"),
    ("CF_API", "api.cloudflare.com"),
    ("RENDER_API", "api.render.com"),
    ("HEROKU", "api.heroku.com"),
    ("RUNPOD", "api.runpod.io rest.runpod.io api.runpod.ai"),
    ("DIGITALOCEAN", "api.digitalocean.com"),
    ("HETZNER", "api.hetzner.cloud"),
    ("HCLOUD", "api.hetzner.cloud"),
    ("LINODE", "api.linode.com"),
    ("VULTR", "api.vultr.com"),
    ("SCALEWAY", "api.scaleway.com"),
    ("TAILSCALE", "api.tailscale.com"),
    ("NGROK", "api.ngrok.com"),
    ("PORKBUN", "api.porkbun.com"),
    ("GODADDY", "api.godaddy.com"),
    ("SENTRY", "sentry.io"),
    ("SNYK", "api.snyk.io"),
    ("GRAFANA", "grafana.com"),
    ("UPTIMEROBOT", "api.uptimerobot.com"),
    // Data. Those with a server for each project have it beside them.
    ("SUPABASE_ACCESS", "api.supabase.com"),
    ("NEON_API", "console.neon.tech"),
    ("TURSO_API", "api.turso.tech"),
    ("PLANETSCALE", "api.planetscale.com"),
    ("PINECONE", "api.pinecone.io"),
    ("AIRTABLE", "api.airtable.com"),
    ("CONTENTFUL", "api.contentful.com cdn.contentful.com"),
    ("CLERK", "api.clerk.com"),
    ("WORKOS", "api.workos.com"),
    // Money and shops
    ("STRIPE", "api.stripe.com"),
    ("PAYPAL", "api-m.paypal.com"),
    ("PADDLE", "api.paddle.com"),
    ("LEMONSQUEEZY", "api.lemonsqueezy.com"),
    ("LEMON_SQUEEZY", "api.lemonsqueezy.com"),
    ("GUMROAD", "api.gumroad.com"),
    ("ETSY", "api.etsy.com openapi.etsy.com"),
    ("POLYGON", "api.polygon.io"),
    ("ALPACA", "api.alpaca.markets paper-api.alpaca.markets data.alpaca.markets"),
    ("COINGECKO", "api.coingecko.com pro-api.coingecko.com"),
    ("COINMARKETCAP", "pro-api.coinmarketcap.com"),
    // Mail and messages
    ("RESEND", "api.resend.com"),
    ("SENDGRID", "api.sendgrid.com"),
    ("POSTMARK", "api.postmarkapp.com"),
    ("MAILGUN", "api.mailgun.net api.eu.mailgun.net"),
    ("BREVO", "api.brevo.com"),
    ("TWILIO", "api.twilio.com"),
    ("SLACK", "slack.com"),
    ("DISCORD", "discord.com"),
    ("TELEGRAM", "api.telegram.org"),
    // Work
    ("NOTION", "api.notion.com"),
    ("LINEAR", "api.linear.app"),
    ("ASANA", "app.asana.com"),
    ("CLICKUP", "api.clickup.com"),
    ("TRELLO", "api.trello.com"),
    ("FIGMA", "api.figma.com"),
    ("HUBSPOT", "api.hubapi.com"),
    ("DEEPL", "api.deepl.com api-free.deepl.com"),
    // Games, videos, maps, weather
    ("ROBLOX", "apis.roblox.com"),
    ("CURSEFORGE", "api.curseforge.com"),
    ("MODRINTH", "api.modrinth.com"),
    ("YOUTUBE", "www.googleapis.com youtube.googleapis.com"),
    ("SPOTIFY", "api.spotify.com"),
    ("TIKTOK", "open.tiktokapis.com"),
    ("TWITTER", "api.x.com api.twitter.com"),
    ("GOOGLE_MAPS", "maps.googleapis.com"),
    ("MAPBOX", "api.mapbox.com"),
    ("OPENWEATHER", "api.openweathermap.org"),
];

fn list(t: &str) -> Vec<String> {
    t.split(' ').map(String::from).collect()
}

/// What the key itself says.
pub fn owner(value: &str) -> Option<Vec<String>> {
    // Those of Supabase have the name of their project in them.
    let project = || {
        let b = Zeroizing::new(URL_SAFE_NO_PAD.decode(value.strip_prefix("ey").and(value.split('.').nth(1))?).ok()?);
        let v: Value = serde_json::from_slice(&b).ok()?;
        host(&format!("{}.supabase.co", v["ref"].as_str().filter(|_| v["iss"] == "supabase")?))
    };
    OWNERS.iter().find(|o| value.len() > o.0.len() + 12 && value.starts_with(o.0)).map(|o| list(o.1)).or_else(|| Some(vec![project()?]))
}

/// The servers that a key with this name is for, if it is one that many have.
pub fn usual(name: &str) -> Option<Vec<String>> {
    let n = format!("_{}_", name.to_uppercase().replace(|c: char| !c.is_ascii_alphanumeric(), "_"));
    // A short one has to be a word of its own: there is no EXA in EXAMPLE.
    let fits = |k: &str| n.contains(&format!("_{k}{}", if k.len() < 6 { "_" } else { "" }));
    KNOWN.iter().filter(|k| fits(k.0)).max_by_key(|k| k.0.len()).map(|k| list(k.1))
}

/// The server in an address that stands in the same file and has the same name, such as SHOP_URL beside SHOP_API_KEY.
pub fn beside(name: &str, all: &[(String, Zeroizing<String>)]) -> Option<String> {
    const ENDS: [&str; 11] = ["URL", "API_URL", "BASE_URL", "API_BASE_URL", "API_BASE", "REST_URL", "ENDPOINT", "API_ENDPOINT", "HOST", "API_HOST", "SERVER"];
    // What only tells the tools of a website that something may be seen.
    let words = |n: &str| n.to_uppercase().split('_').skip_while(|w| ["NEXT", "PUBLIC", "VITE", "NUXT", "EXPO", "REACT", "APP"].contains(w)).map(String::from).collect::<Vec<_>>();
    let own = words(name);
    all.iter()
        .filter(|(_, v)| v.starts_with("https://"))
        .filter_map(|(n, v)| {
            let w = words(n);
            let same = own.iter().zip(&w).take_while(|(a, b)| a == b).count();
            let ok = same > 0 && ENDS.contains(&w[same..].join("_").as_str());
            Some((same, host(v).filter(|h| ok && h.contains('.'))?))
        })
        .max_by_key(|l| l.0)
        .map(|l| l.1)
}

/// Agents that take the key of whoever makes their models out of the variables, and need no plan.
pub const KEYED: [&str; 6] = ["opencode", "hermes", "aider", "crush", "goose", "pi"];
/// These variables, the one that opens most models first.
const MODELS: [&str; 9] = ["OPENROUTER_API_KEY", "ANTHROPIC_API_KEY", "OPENAI_API_KEY", "GEMINI_API_KEY", "XAI_API_KEY", "MISTRAL_API_KEY", "DEEPSEEK_API_KEY", "GROQ_API_KEY", "MOONSHOT_API_KEY"];
/// The variables in which this agent looks for a key.
pub fn wanted(agent: &str) -> &'static [&'static str] {
    if KEYED.contains(&agent) { &MODELS } else { &[] }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_leads_to_its_server() {
        for (n, h) in [
            ("MY_OPENAI_API_KEY", "api.openai.com"), ("OPENAIKEY", "api.openai.com"), ("exa-key", "api.exa.ai"), ("SUPABASE_ACCESS_TOKEN", "api.supabase.com"), ("ROBLOX_MOB_CAPTURE_API_KEY", "apis.roblox.com"),
            ("GOOGLE_MAPS_API_KEY", "maps.googleapis.com"), ("PORKBUN_SECRET_API_KEY", "api.porkbun.com"), ("YOUTUBE_API_KEY", "www.googleapis.com youtube.googleapis.com"),
        ] {
            assert_eq!(usual(n).map(|l| l.join(" ")).as_deref(), Some(h), "{n}");
        }
        for n in ["DATABASE_URL", "EXAMPLE_KEY", "SUPABASE_SERVICE_ROLE_KEY", "HFOO_KEY", "SHOP_API_KEY"] {
            assert_eq!(usual(n), None, "{n}");
        }
        for (k, h) in KNOWN.iter().chain(&OWNERS) {
            assert!(h.split(' ').all(|h| host(h).as_deref() == Some(h)), "{k}: {h}");
        }
        let key = format!("eyJh.{}.sig", URL_SAFE_NO_PAD.encode(r#"{"iss":"supabase","ref":"abcd","role":"service_role"}"#));
        assert_eq!(owner(&key), Some(vec!["abcd.supabase.co".into()]));
        assert_eq!(owner(&format!("eyJh.{}.sig", URL_SAFE_NO_PAD.encode(r#"{"iss":"me","ref":"abcd"}"#))), None);
    }

    #[test]
    fn every_service_of_ours_is_known() {
        let limits = crate::limits::SERVICES.iter().filter_map(|s| if let crate::limits::Needs::Key(env, _) = s.needs { Some((env, "")) } else { None });
        let writers = crate::boost::WRITERS.iter().filter_map(|w| if let crate::boost::Way::Key(env, _, url) = w.way { Some((env, url)) } else { None });
        for (env, url) in limits.chain(writers).chain(crate::voice::APIS.iter().map(|a| (a.env, a.url))) {
            let l = usual(env).unwrap_or_else(|| panic!("{env}"));
            assert!(url.is_empty() || l.contains(&host(url).unwrap()), "{env}: {url}");
        }
        assert_eq!((usual("KIMI_CODE_API_KEY"), usual("Z_AI_API_KEY")), (Some(vec!["api.kimi.com".into()]), Some(vec!["api.z.ai".into()])));
        for a in KEYED {
            assert!(crate::app::AGENTS.iter().any(|k| k.0 == a) && wanted(a).iter().all(|v| usual(v).is_some()), "{a}");
        }
        assert!(wanted("claude").is_empty());
    }

    #[test]
    fn an_address_beside_it_says_where_it_goes() {
        let l: Vec<(String, Zeroizing<String>)> = [
            ("NEXT_PUBLIC_SUPABASE_URL", "https://abcd.supabase.co"), ("DISCORD_INVITE_URL", "https://discord.gg/x"), ("SHOP_BASE_URL", "https://api.shop.example.com/v1"), ("SHOP_EU_URL", "https://eu.shop.example.com"), ("LOCAL_URL", "http://localhost:3000"),
        ].map(|(n, v)| (n.to_string(), Zeroizing::new(v.to_string()))).into();
        let is = |n: &str, h: Option<&str>| assert_eq!(beside(n, &l).as_deref(), h, "{n}");
        is("SUPABASE_SERVICE_ROLE_KEY", Some("abcd.supabase.co"));
        is("SHOP_API_KEY", Some("api.shop.example.com"));
        is("SHOP_EU_API_KEY", Some("eu.shop.example.com"));
        is("DISCORD_TOKEN", None);
        is("LOCAL_KEY", None);
        is("OTHER_KEY", None);
    }
}
