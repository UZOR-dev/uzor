if (key === "market") {
    const file = dock === 48 ? "mlc-chart.html" : "mlc-desktop.html";
    if (app.file !== file) {
        if (app.main) {
            clearTimeout(app.main.timer);
            app.main.port?.close();
            app.main.frame.remove();
            app.main = undefined;
        }
        app.file = file;
    }
}
if (!app.main) mount(app);
