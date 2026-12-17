import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import App from './App'
import './index.css'
import { applyTheme, getStoredTheme } from './lib/theme'
import { initDesktopBridge } from './lib/desktopBridge'
import { initArtCraftPreloader, disableDefaultWebBehaviors } from './lib/artcraftPreloader'

initDesktopBridge();
applyTheme(getStoredTheme());
initArtCraftPreloader();

disableDefaultWebBehaviors(window, false);

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <App />
  </StrictMode>
)
