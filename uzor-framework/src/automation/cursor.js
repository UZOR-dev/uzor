// A purely visual projection of the native automation pointer. Nothing
// listens for or synthesizes mouse input. Only fixed assets enter the SVG.
(() => {
    const art = __UZOR_CURSOR_ART__;
    let el, lastIcon, current;
    function draw(data) {
        current = data;
        if (!data) { el?.remove(); el = lastIcon = null; return; }
        if (!document.documentElement) return;
        const [px, py, w, h, hostIcon, size, guestHit] = data;
        const k = innerWidth / w, x = px * k, y = py * innerHeight / h, scale = size * k / 32;
        if (!(w > 0 && h > 0 && k > 0) || x < -size*k || y < -size*k ||
            x > innerWidth+size*k || y > innerHeight+size*k) {
            if (el) el.style.display = 'none';
            return;
        }
        let name = hostIcon;
        if (guestHit) {
            const target = document.elementFromPoint(x, y);
            if (target) {
                const css = getComputedStyle(target).cursor.split(',').pop().trim();
                if (css === 'auto') {
                    if (target.closest('a[href],button,[role=button],select,summary')) name = 'pointer';
                    else if (target.isContentEditable || target.matches('input,textarea')) name = 'text';
                } else if (Object.hasOwn(art, css)) name = css;
            }
        }
        if (name === 'none') { if (el) el.style.display = 'none'; return; }
        const [svg, hx, hy] = art[name] || art.default;
        if (!el) {
            el = document.createElement('div');
            el.setAttribute('aria-hidden', 'true');
            el.inert = true;
            el.style.cssText = 'all:initial;position:fixed;top:0;left:0;z-index:2147483647;pointer-events:none!important;contain:strict;width:32px;height:32px;transform-origin:0 0';
            el.attachShadow({mode:'open'});
        }
        if (!el.isConnected) document.documentElement.appendChild(el);
        if (name !== lastIcon) {
            el.shadowRoot.innerHTML = svg;
            el.shadowRoot.firstChild.style.cssText = 'display:block;width:100%;height:100%;pointer-events:none';
            lastIcon = name;
        }
        el.style.display = 'block';
        el.style.transform = 'translate3d(' + (x-hx*scale) + 'px,' + (y-hy*scale) + 'px,0) scale(' + scale + ')';
    }
    window.__uzorCursor = draw;
    addEventListener('DOMContentLoaded', () => draw(current), {once:true});
    addEventListener('resize', () => { if (current) draw(current); });
})();
