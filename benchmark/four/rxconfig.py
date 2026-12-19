import reflex as rx
config = rx.Config(app_name="reflexdemo",frontend_port=4714,backend_port=4712,
    backend_host="127.0.0.1",api_url="http://127.0.0.1:4712",
    telemetry_enabled=False,disable_plugins=[rx.plugins.SitemapPlugin,rx.plugins.TailwindV4Plugin])
