<script>
  import HotkeyField from '../../components/settings/HotkeyField.svelte';
  import { readConfig, saveConfig } from '../../lib/config-store.svelte.js';
  import { t } from '../../lib/i18n.js';

  const config = readConfig();

  function onBindingChange(binding) {
    saveConfig({ hotkey_binding: binding });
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
