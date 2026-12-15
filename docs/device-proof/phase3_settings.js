const out = {};
__ui.nav('Settings');
await __ui.waitFor(() => __ui.qa('button').some((b) => (b.innerText || '').trim() === 'Test free model'), 15000, 'settings profile');
out.profileCard = __ui.q('.profile-card')?.innerText?.slice(0, 1200) ?? null;
__ui.clickText('Test free model');
await __ui.waitFor(() => __ui.byTest('test-result') || __ui.byTest('provider-profiles-error'), 120000, 'free model test result');
const freeResult = __ui.byTest('test-result');
out.freeStatus = freeResult ? (freeResult.className.includes('result-success') ? 'success' : 'failure') : null;
out.freeErrorCode = freeResult?.getAttribute('data-error-code') ?? null;
out.freeText = freeResult?.innerText ?? null;
const switchBtn = __ui.qa('button').find((b) => (b.innerText || '').includes('Switch to NVIDIA NIM fallback'));
out.switchToNimOffered = Boolean(switchBtn);
if (switchBtn) {
  switchBtn.click();
  await __ui.waitFor(() => __ui.byTest('active-badge-nvidia-nim'), 15000, 'nim active');
  out.afterSwitchActive = __ui.text('[data-testid="active-badge-nvidia-nim"]');
  // Test NIM call with no saved key (if no key exists) to verify the fallback error state.
  const nimStatus = __ui.text('[data-testid="nim-key-status"]');
  out.nimKeyStatus = nimStatus;
  __ui.clickText('Test NIM fallback');
  await __ui.waitFor(() => __ui.byTest('nim-test-result'), 90000, 'nim test result');
  const nimResult = __ui.byTest('nim-test-result');
  out.nimStatus = nimResult?.className.includes('result-success') ? 'success' : 'failure';
  out.nimErrorCode = nimResult?.getAttribute('data-error-code') ?? null;
  out.nimText = nimResult?.innerText ?? null;
  // Switch back to the free profile for the rest of the pass.
  const backBtn = __ui.qa('button').find((b) => (b.innerText || '').trim() === 'Use free OpenCode profile');
  if (backBtn) {
    backBtn.click();
    await __ui.waitFor(() => __ui.byTest('active-badge-opencode-free'), 15000, 'free active');
    out.switchedBack = true;
  } else {
    const fallbackBack = __ui.qa('button').find((b) => (b.innerText || '').includes('Switch to free OpenCode profile'));
    if (fallbackBack) {
      fallbackBack.click();
      await __ui.waitFor(() => __ui.byTest('active-badge-opencode-free'), 15000, 'free active');
      out.switchedBack = true;
    }
  }
}
return out;
