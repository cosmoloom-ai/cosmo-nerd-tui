//! Logos and icons for diagram nodes as Nerd Font glyphs: the desktop app
//! draws a technology's logo (Simple Icons) or a Lucide icon above a
//! node's title; here each is the Nerd Font glyph of the same thing (or,
//! for a managed database, the database glyph in the vendor's colour, as
//! the desktop does). Names from the Nerd Fonts glyph list (glyphnames.json).

/// The glyph of a technology logo, by its Simple Icons slug.
pub fn tech(slug: &str) -> Option<&'static str> {
    Some(match slug {
        "alibabacloud" => "\u{f0163}", // md-cloud_outline
        "amazonaurora" => "\u{f01bc}", // md-database
        "amazondocumentdb" => "\u{f01bc}", // md-database
        "amazondynamodb" => "\u{e7c8}", // dev-dynamodb
        "amazonelasticache" => "\u{f01bc}", // md-database
        "amazonkeyspaces" => "\u{f01bc}", // md-database
        "amazonneptune" => "\u{f01bc}", // md-database
        "amazonrds" => "\u{f01bc}", // md-database
        "amazonredshift" => "\u{f01bc}", // md-database
        "android" => "\u{e70e}", // dev-android
        "angular" => "\u{e753}", // dev-angular
        "ansible" => "\u{e723}", // dev-ansible
        "anthropic" => "\u{ec82}", // cod-claude
        "apachecassandra" => "\u{e789}", // dev-cassandra
        "apachekafka" => "\u{e72e}", // dev-apachekafka
        "apachepulsar" => "\u{e872}", // dev-pulsar
        "apple" => "\u{e711}", // dev-apple
        "argo" => "\u{e734}", // dev-argocd
        "auth0" => "\u{f0bc5}", // md-shield_key_outline
        "aws" => "\u{e7ad}", // dev-aws
        "azure" => "\u{e754}", // dev-azure
        "azurecacheforredis" => "\u{f01bc}", // md-database
        "azurecosmosdb" => "\u{f01bc}", // md-database
        "azuremysql" => "\u{f01bc}", // md-database
        "azurepostgresql" => "\u{f01bc}", // md-database
        "azuresqldatabase" => "\u{e75b}", // dev-azuresqldatabase
        "azuretablestorage" => "\u{f01bc}", // md-database
        "bentoml" => "\u{f1837}", // md-food_takeout_box_outline
        "bun" => "\u{e76f}", // dev-bun
        "c" => "\u{e771}", // dev-c
        "celery" => "\u{f0e66}", // md-sprout
        "claude" => "\u{ec82}", // cod-claude
        "clickhouse" => "\u{e8fe}", // dev-clickhouse
        "cloudflare" => "\u{e792}", // dev-cloudflare
        "couchbase" => "\u{e7a0}", // dev-couchbase
        "cplusplus" => "\u{e7a3}", // dev-cplusplus
        "dart" => "\u{e798}", // dev-dart
        "dask" => "\u{f104a}", // md-graph_outline
        "databricks" => "\u{f0f59}", // md-layers_triple_outline
        "deno" => "\u{e7c0}", // dev-denojs
        "digitalocean" => "\u{e7ae}", // dev-digitalocean
        "django" => "\u{e71d}", // dev-django
        "docker" => "\u{e7b0}", // dev-docker
        "dotnet" => "\u{e77f}", // dev-dotnet
        "duckdb" => "\u{e908}", // dev-duckdb
        "dvc" => "\u{f0cff}", // md-database_sync
        "elasticsearch" => "\u{e7ca}", // dev-elasticsearch
        "elixir" => "\u{e7cd}", // dev-elixir
        "express" => "\u{e7d3}", // dev-express
        "fastapi" => "\u{e7d5}", // dev-fastapi
        "firebase" => "\u{e787}", // dev-firebase
        "flask" => "\u{e7dc}", // dev-flask
        "flutter" => "\u{e7dd}", // dev-flutter
        "githubactions" => "\u{e7e9}", // dev-githubactions
        "gitlab" => "\u{e7eb}", // dev-gitlab
        "go" => "\u{e724}", // dev-go
        "googlealloydb" => "\u{f01bc}", // md-database
        "googlebigquery" => "\u{f01bc}", // md-database
        "googlebigtable" => "\u{f01bc}", // md-database
        "googlecloud" => "\u{e7f1}", // dev-googlecloud
        "googlecloudsql" => "\u{f01bc}", // md-database
        "googlefirestore" => "\u{f01bc}", // md-database
        "googlegemini" => "\u{f0ae2}", // md-star_four_points
        "googlememorystore" => "\u{f01bc}", // md-database
        "googlespanner" => "\u{f01bc}", // md-database
        "gradio" => "\u{f0a1d}", // md-view_dashboard_outline
        "grafana" => "\u{e7f3}", // dev-grafana
        "graphql" => "\u{e7f4}", // dev-graphql
        "helm" => "\u{e7fb}", // dev-helm
        "hetzner" => "\u{f048b}", // md-server
        "html5" => "\u{e736}", // dev-html5
        "huggingface" => "\u{f01f5}", // md-emoticon_happy_outline
        "javascript" => "\u{e781}", // dev-javascript
        "jenkins" => "\u{e767}", // dev-jenkins
        "jupyter" => "\u{e80f}", // dev-jupyter
        "keras" => "\u{e817}", // dev-keras
        "keycloak" => "\u{f0bc5}", // md-shield_key_outline
        "kotlin" => "\u{e81b}", // dev-kotlin
        "kubernetes" => "\u{e81d}", // dev-kubernetes
        "langchain" => "\u{f0339}", // md-link_variant
        "laravel" => "\u{e73f}", // dev-laravel
        "linux" => "\u{e712}", // dev-linux
        "mariadb" => "\u{e828}", // dev-mariadb
        "microsoftsqlserver" => "\u{e82e}", // dev-microsoftsqlserver
        "milvus" => "\u{f0866}", // md-database_search
        "minio" => "\u{f1416}", // md-bucket_outline
        "mistralai" => "\u{f059d}", // md-weather_windy
        "mlflow" => "\u{f0e93}", // md-chart_timeline_variant
        "mongodb" => "\u{e7a4}", // dev-mongodb
        "mqtt" => "\u{f0003}", // md-access_point
        "mysql" => "\u{e704}", // dev-mysql
        "natsdotio" => "\u{e8f0}", // dev-nats
        "neo4j" => "\u{e839}", // dev-neo4j
        "nestjs" => "\u{e83b}", // dev-nestjs
        "netlify" => "\u{e83c}", // dev-netlify
        "nextdotjs" => "\u{e83e}", // dev-nextjs
        "nginx" => "\u{e776}", // dev-nginx
        "nodedotjs" => "\u{e719}", // dev-nodejs
        "numpy" => "\u{e84a}", // dev-numpy
        "nvidia" => "\u{f08ae}", // md-expansion_card
        "ollama" => "\u{f167a}", // md-robot_outline
        "onnx" => "\u{f10f2}", // md-hexagon_multiple_outline
        "openapiinitiative" => "\u{e852}", // dev-openapi
        "openjdk" => "\u{e738}", // dev-java
        "opensearch" => "\u{f0349}", // md-magnify
        "opentelemetry" => "\u{e858}", // dev-opentelemetry
        "oracledatabase" => "\u{e859}", // dev-oracle
        "pandas" => "\u{e85d}", // dev-pandas
        "php" => "\u{e73d}", // dev-php
        "polars" => "\u{f18fb}", // md-teddy_bear
        "postgresql" => "\u{e76e}", // dev-postgresql
        "prometheus" => "\u{e870}", // dev-prometheus
        "python" => "\u{e73c}", // dev-python
        "pytorch" => "\u{e87b}", // dev-pytorch
        "qdrant" => "\u{f0866}", // md-database_search
        "rabbitmq" => "\u{e882}", // dev-rabbitmq
        "ray" => "\u{f05a8}", // md-white_balance_sunny
        "react" => "\u{e7ba}", // dev-react
        "redhatopenshift" => "\u{e7bb}", // dev-redhat
        "redis" => "\u{e76d}", // dev-redis
        "ruby" => "\u{e739}", // dev-ruby
        "rubyonrails" => "\u{e73b}", // dev-ruby_on_rails
        "rust" => "\u{e7a8}", // dev-rust
        "scala" => "\u{e737}", // dev-scala
        "scikitlearn" => "\u{e89b}", // dev-scikitlearn
        "scipy" => "\u{f04a0}", // md-sigma
        "sentry" => "\u{e89f}", // dev-sentry
        "snowflake" => "\u{f0717}", // md-snowflake
        "spring" => "\u{e8ac}", // dev-spring
        "sqlite" => "\u{e7c4}", // dev-sqlite
        "streamlit" => "\u{e8b4}", // dev-streamlit
        "supabase" => "\u{e8b6}", // dev-supabase
        "svelte" => "\u{e8b7}", // dev-svelte
        "swift" => "\u{e755}", // dev-swift
        "tailwindcss" => "\u{e8ba}", // dev-tailwindcss
        "tensorflow" => "\u{e8bc}", // dev-tensorflow
        "terraform" => "\u{e8bd}", // dev-terraform
        "typescript" => "\u{e8ca}", // dev-typescript
        "vercel" => "\u{e8d3}", // dev-vercel
        "vite" => "\u{e8d6}", // dev-vite
        "vuedotjs" => "\u{e8dc}", // dev-vuejs
        "weightsandbiases" => "\u{f0c50}", // md-chart_bell_curve
        _ => return None,
    })
}

/// The glyph of a Lucide icon, by its name.
pub fn lucide(name: &str) -> Option<&'static str> {
    Some(match name {
        "activity" => "\u{f0430}", // md-pulse
        "arrow-down-to-line" => "\u{f0792}", // md-arrow_collapse_down
        "arrow-left-right" => "\u{f0e73}", // md-arrow_left_right
        "audio-waveform" => "\u{f147d}", // md-waveform
        "battery-full" => "\u{f0079}", // md-battery
        "binary" => "\u{f03a0}", // md-numeric
        "book-check" => "\u{f14f4}", // md-book_check_outline
        "bot" => "\u{f06a9}", // md-robot
        "box" => "\u{f01a7}", // md-cube_outline
        "boxes" => "\u{f03d6}", // md-package_variant
        "brain" => "\u{f09d1}", // md-brain
        "bug" => "\u{f00e4}", // md-bug
        "building-2" => "\u{f0991}", // md-office_building
        "cable" => "\u{f1394}", // md-cable_data
        "chart-column" => "\u{f0128}", // md-chart_bar
        "circuit-board" => "\u{f0697}", // md-developer_board
        "clock" => "\u{f0150}", // md-clock_outline
        "cloud" => "\u{f0163}", // md-cloud_outline
        "cog" => "\u{f0493}", // md-cog
        "combine" => "\u{f0f5c}", // md-merge
        "container" => "\u{f0868}", // md-docker
        "cpu" => "\u{f0ee0}", // md-cpu_64_bit
        "database" => "\u{f01bc}", // md-database
        "database-zap" => "\u{f0866}", // md-database_search
        "dices" => "\u{f076e}", // md-dice_multiple
        "dumbbell" => "\u{f01e6}", // md-dumbbell
        "file-code" => "\u{f102b}", // md-file_code_outline
        "flask-conical" => "\u{f0096}", // md-flask_outline
        "folder" => "\u{f0256}", // md-folder_outline
        "funnel" => "\u{f0233}", // md-filter_outline
        "gauge" => "\u{f029a}", // md-gauge
        "globe" => "\u{f059f}", // md-web
        "grid-3x3" => "\u{f02c1}", // md-grid
        "hard-drive" => "\u{f02ca}", // md-harddisk
        "key" => "\u{f0306}", // md-key
        "key-round" => "\u{f030b}", // md-key_variant
        "layers" => "\u{f09fe}", // md-layers_outline
        "library" => "\u{f0331}", // md-library
        "memory-stick" => "\u{f035b}", // md-memory
        "message-square-text" => "\u{f036a}", // md-message_text_outline
        "microchip" => "\u{f061a}", // md-chip
        "minus" => "\u{f0374}", // md-minus
        "mobile" => "\u{f011c}", // md-cellphone
        "monitor" => "\u{f0379}", // md-monitor
        "network" => "\u{f0317}", // md-lan
        "notebook-pen" => "\u{f14e9}", // md-notebook_edit_outline
        "package" => "\u{f03d7}", // md-package_variant_closed
        "plug" => "\u{f1425}", // md-power_plug_outline
        "power" => "\u{f0425}", // md-power
        "radio-tower" => "\u{f043b}", // md-radio_tower
        "repeat" => "\u{f0456}", // md-repeat
        "rocket" => "\u{f14df}", // md-rocket_launch_outline
        "rows-3" => "\u{f1296}", // md-tray_full
        "scan-eye" => "\u{f06d0}", // md-eye_outline
        "settings-2" => "\u{f1542}", // md-tune_variant
        "shield" => "\u{f0499}", // md-shield_outline
        "shield-alert" => "\u{f0ecd}", // md-shield_alert_outline
        "shield-check" => "\u{f0cc8}", // md-shield_check_outline
        "shield-half" => "\u{f0780}", // md-shield_half_full
        "shrink" => "\u{f0615}", // md-arrow_collapse
        "sliders-horizontal" => "\u{f062e}", // md-tune
        "sparkles" => "\u{f0674}", // md-creation
        "square-function" => "\u{f0871}", // md-function_variant
        "table-2" => "\u{f04eb}", // md-table
        "tags" => "\u{f12f7}", // md-tag_multiple_outline
        "target" => "\u{f04fe}", // md-target
        "user" => "\u{f0004}", // md-account
        "waypoints" => "\u{f0d3d}", // md-transit_connection_variant
        "workflow" => "\u{f199c}", // md-sitemap_outline
        "zap" => "\u{f140c}", // md-lightning_bolt_outline
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_logo_the_desktop_draws_has_a_glyph() {
        for (slug, _, _) in cosmo_core::tech::TECH {
            assert!(tech(slug).is_some(), "{slug}");
        }
        for name in ["box", "cloud", "database", "building-2", "bot", "globe", "rows-3", "cpu", "shield-check", "book-check", "file-code"] {
            assert!(lucide(name).is_some(), "{name}");
        }
    }
}
