/* SproutCrew — 3D Motion, Scroll Reveals & Interactive Stage
   Zero external dependencies. Honors prefers-reduced-motion. */
(() => {
  const reduced = window.matchMedia('(prefers-reduced-motion: reduce)');
  const finePointer = window.matchMedia('(hover: hover) and (pointer: fine)');

  if (!reduced.matches) {
    document.documentElement.classList.add('has-3d');
  }

  /* 1. Scroll-triggered 3D reveals */
  const reveals = [...document.querySelectorAll('[data-reveal]')];
  if (reveals.length) {
    if (reduced.matches || !('IntersectionObserver' in window)) {
      reveals.forEach(el => el.classList.add('is-visible'));
    } else {
      const io = new IntersectionObserver(
        entries => {
          for (const entry of entries) {
            if (entry.isIntersecting) {
              entry.target.classList.add('is-visible');
              io.unobserve(entry.target);
            }
          }
        },
        { threshold: 0.12, rootMargin: '0px 0px -40px 0px' }
      );
      reveals.forEach(el => io.observe(el));

      /* Ensure anything already near the top of the viewport reveals immediately */
      requestAnimationFrame(() => {
        const vh = window.innerHeight || 900;
        reveals.forEach(el => {
          const r = el.getBoundingClientRect();
          if (r.top < vh * 0.94 && r.bottom > 0) {
            el.classList.add('is-visible');
            io.unobserve(el);
          }
        });
      });
    }
  }

  /* 2. Scroll-linked 3D unfold for the Hero Mac Stage */
  const stage = document.querySelector('[data-scroll-3d]');
  if (stage && !reduced.matches) {
    let raf = 0;
    const updateScroll3D = () => {
      raf = 0;
      const rect = stage.getBoundingClientRect();
      const vh = window.innerHeight || 900;
      /* 0 when top is near lower viewport, 1 when comfortably in view */
      const raw = (vh * 0.92 - rect.top) / (vh * 0.62);
      const t = Math.max(0, Math.min(1, raw));
      const ease = 1 - Math.pow(1 - t, 3);
      const rx = (1 - ease) * 16;
      const scale = 0.945 + ease * 0.055;
      stage.style.setProperty('--scroll-rx', rx.toFixed(2) + 'deg');
      stage.style.setProperty('--scroll-scale', scale.toFixed(4));
    };
    const onScroll = () => {
      if (!raf) raf = requestAnimationFrame(updateScroll3D);
    };
    window.addEventListener('scroll', onScroll, { passive: true });
    window.addEventListener('resize', onScroll, { passive: true });
    updateScroll3D();
  }

  /* 3. Pointer-tracked 3D tilt & specular sheen */
  if (finePointer.matches && !reduced.matches) {
    const tiltEls = document.querySelectorAll('[data-tilt]');
    tiltEls.forEach(el => {
      const maxDeg = Number(el.dataset.tilt) || 5;
      el.addEventListener('pointermove', e => {
        const r = el.getBoundingClientRect();
        if (!r.width || !r.height) return;
        const px = (e.clientX - r.left) / r.width;
        const py = (e.clientY - r.top) / r.height;
        const ry = (px - 0.5) * maxDeg * 2;
        const rx = (0.5 - py) * maxDeg * 2;
        el.style.setProperty('--rx', rx.toFixed(2) + 'deg');
        el.style.setProperty('--ry', ry.toFixed(2) + 'deg');
        el.style.setProperty('--mx', (px * 100).toFixed(1) + '%');
        el.style.setProperty('--my', (py * 100).toFixed(1) + '%');
      });
      el.addEventListener('pointerleave', () => {
        el.style.setProperty('--rx', '0deg');
        el.style.setProperty('--ry', '0deg');
      });
    });

    /* Floating 3D Approval Portal Emblem tracks pointer across its hero */
    document.querySelectorAll('.portal-emblem-3d').forEach(emblem => {
      const scope = emblem.closest('section, main') || document.body;
      scope.addEventListener('pointermove', e => {
        const r = emblem.getBoundingClientRect();
        const cx = r.left + r.width / 2;
        const cy = r.top + r.height / 2;
        const dx = Math.max(-1, Math.min(1, (e.clientX - cx) / 360));
        const dy = Math.max(-1, Math.min(1, (e.clientY - cy) / 360));
        emblem.style.setProperty('--ry', (dx * 22).toFixed(2) + 'deg');
        emblem.style.setProperty('--rx', (-dy * 20).toFixed(2) + 'deg');
      });
      scope.addEventListener('pointerleave', () => {
        emblem.style.setProperty('--rx', '10deg');
        emblem.style.setProperty('--ry', '-12deg');
      });
    });

    /* Subtle Y tilt on the Hero Mac Stage */
    if (stage) {
      stage.addEventListener('pointermove', e => {
        const r = stage.getBoundingClientRect();
        const px = (e.clientX - r.left) / r.width;
        const py = (e.clientY - r.top) / r.height;
        stage.style.setProperty('--tilt-ry', ((px - 0.5) * 6).toFixed(2) + 'deg');
        stage.style.setProperty('--mx', (px * 100).toFixed(1) + '%');
        stage.style.setProperty('--my', (py * 100).toFixed(1) + '%');
      });
      stage.addEventListener('pointerleave', () => {
        stage.style.setProperty('--tilt-ry', '0deg');
      });
    }
  }

  /* 4. Hero Interactive Mac Stage (view switcher + Dark/Light 3D flip + approve micro-demo) */
  const stageRoot = document.querySelector('[data-stage-root]');
  if (stageRoot) {
    const tabs = [...stageRoot.querySelectorAll('.stage-tab')];
    const themeBtn = stageRoot.querySelector('.stage-theme-btn');
    const imgs = [...stageRoot.querySelectorAll('.mac-screen img')];
    const titleEl = stageRoot.querySelector('[data-stage-title]');
    const approveBtn = stageRoot.querySelector('.stage-approve-btn');
    const floatCopy = stageRoot.querySelector('.stage-float-copy');
    let currentView = 'plan';
    let currentTheme = 'dark';

    const labels = {
      plan: 'SproutCrew — Board · Approve plan',
      brief: 'SproutCrew — New project',
      findings: 'SproutCrew — Second check & deliverables',
    };

    const syncImages = () => {
      imgs.forEach(img => {
        const match = img.dataset.view === currentView && img.dataset.theme === currentTheme;
        img.classList.toggle('active', match);
      });
      if (titleEl) titleEl.textContent = labels[currentView] || 'SproutCrew';
    };

    tabs.forEach(tab => {
      tab.addEventListener('click', () => {
        currentView = tab.dataset.view;
        tabs.forEach(t => t.setAttribute('aria-pressed', String(t === tab)));
        syncImages();
      });
    });

    if (themeBtn) {
      themeBtn.addEventListener('click', () => {
        currentTheme = currentTheme === 'dark' ? 'light' : 'dark';
        themeBtn.textContent = currentTheme === 'dark' ? 'Theme: Dark' : 'Theme: Light';
        if (stage && !reduced.matches) {
          stage.classList.remove('is-flipping');
          void stage.offsetWidth;
          stage.classList.add('is-flipping');
        }
        syncImages();
      });
    }

    if (approveBtn && floatCopy) {
      let approved = false;
      approveBtn.addEventListener('click', () => {
        approved = !approved;
        approveBtn.classList.toggle('approved', approved);
        if (approved) {
          approveBtn.textContent = 'Approved · Running';
          floatCopy.innerHTML = '<strong>Claude</strong> writing · <strong>Mistral</strong> queued · <strong>$5 cap</strong> active';
        } else {
          approveBtn.textContent = 'Approve and start';
          floatCopy.innerHTML = 'Nothing runs until you click approve · <strong>$5 cap</strong>';
        }
      });
    }
  }

  /* 5. Screenshot Lightbox */
  const lightbox = document.querySelector('dialog.p-lightbox');
  if (lightbox) {
    const imgEl = lightbox.querySelector('img');
    const titleEl = lightbox.querySelector('strong');
    document.querySelectorAll('[data-lightbox]').forEach(link => {
      link.addEventListener('click', e => {
        if (e.metaKey || e.ctrlKey || e.shiftKey || !lightbox.showModal) return;
        e.preventDefault();
        imgEl.src = link.getAttribute('href');
        imgEl.alt = link.dataset.lightbox || '';
        titleEl.textContent = link.dataset.lightbox || 'Preview';
        lightbox.showModal();
      });
    });
    lightbox.addEventListener('click', e => {
      if (e.target === lightbox) lightbox.close();
    });
  }

  /* 6. Cookie-free, session-only source attribution (?src= / ?ref= / ?utm_source= / referrer) */
  const cleanSrc = v => {
    const s = String(v || '').trim().toLowerCase().replace(/^www\./, '');
    return /^[a-z0-9][a-z0-9._-]{0,49}$/.test(s) && s !== 'direct' && s !== 'sproutcrew.app' ? s : '';
  };
  let scSrc = '';
  try {
    const params = new URLSearchParams(location.search);
    const paramSrc = cleanSrc(params.get('src') || params.get('ref') || params.get('utm_source'));
    let refHost = '';
    if (!paramSrc && document.referrer) {
      try {
        refHost = cleanSrc(new URL(document.referrer).hostname);
      } catch {}
    }
    const detected = paramSrc || refHost;
    if (detected) {
      sessionStorage.setItem('sc_src', detected);
    }
    scSrc = cleanSrc(sessionStorage.getItem('sc_src'));
  } catch {}
  const attachReleaseSource = url => {
    if (!scSrc || !url || !url.startsWith('https://download.sproutcrew.app/releases/')) return url;
    try {
      const u = new URL(url);
      if (!u.searchParams.has('src')) u.searchParams.set('src', scSrc);
      return u.toString();
    } catch {
      return url;
    }
  };
  window.__scAttachReleaseSource = attachReleaseSource;
  if (scSrc) {
    document.querySelectorAll('a[href^="https://download.sproutcrew.app/releases/"]').forEach(link => {
      link.href = attachReleaseSource(link.href);
    });
  }
})();
