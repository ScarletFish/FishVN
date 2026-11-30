<script>
  import HotkeyField from '../../components/settings/HotkeyField.svelte';
  import PathField from '../../components/PathField.svelte';
  import { api } from '../../lib/api.js';
  import { readConfig, saveConfig } from '../../lib/config-store.svelte.js';
  import { pickDirectory } from '../../lib/pick-path.js';
  import { t } from '../../lib/i18n.js';

  const config = readConfig();

  let screenshotDir = $state(config.screenshot_dir ?? '');

  function onBindingChange(binding) {
    saveConfig({ hotkey_binding: binding });
  }

  function onScreenshotBindingChange(binding) {
    saveConfig({ screenshot_hotkey_binding: binding });
  }
</script>

<section class="settings-section" id="settings-hotkey">
  <h2 class="settings-section__title">{t('settings.hotkeyTab')}</h2>

  <div class="settings-card">
    <div class="form-group">
      <div class="form-row">
        <div class="form-row-text">
          <span class="form-row-title">{t('settings.hotkey')}</span>
          <span class="form-row-desc">{t('settings.hotkeyHint')}</span>
        </div>
        <HotkeyField value={config.hotkey_binding} onchange={onBindingChange} />
      </div>
    </div>

    <div class="form-group">
      <div class="form-row">
        <span class="form-row-label">{t('settings.screenshotHotkey')}</span>
        <HotkeyField
          value={config.screenshot_hotkey_binding}
          onchange={onScreenshotBindingChange}
          label="settings.screenshotHotkey"
          validate={(binding) => api.validateScreenshotHotkey(binding)}
        />
      </div>
      <div class="screenshot-dir">
        <div class="form-label">{t('settings.screenshotDir')}</div>
        <PathField
          bind:value={screenshotDir}
          picker={pickDirectory}
          pickerTitle={t('settings.screenshotPickDir')}
          oncommit={(picked) => saveConfig({ screenshot_dir: (picked ?? '').trim() })}
          placeholder={t('settings.screenshotDirPlaceholder')}
          ariaLabel={t('settings.screenshotDir')}
        />
        <p class="form-hint">{t('settings.screenshotDirHint')}</p>
      </div>
    </div>

    <div class="form-group">
      <div class="form-row">
        <span class="form-row-label">{t('settings.muteOnBlur')}</span>
        <label class="toggle-switch" for="settings-mute-on-blur">
          <input
            id="settings-mute-on-blur"
            type="checkbox"
            aria-label={t('settings.muteOnBlur')}
            checked={config.mute_on_blur}
            onchange={(e) => saveConfig({ mute_on_blur: e.target.checked })}
          />
          <span class="toggle-slider"></span>
        </label>
      </div>
      <p class="form-hint">{t('settings.muteOnBlurHint')}</p>
    </div>
  </div>
</section>

<style>
  .screenshot-dir {
    margin-top: var(--space-4);
  }
</style>
