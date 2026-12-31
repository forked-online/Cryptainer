import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import App from './App';
import { connect, keepClearOfBars } from './ipc';
import { applyTheme } from './settings';
import './app.css';

applyTheme();
keepClearOfBars();
const root = document.getElementById('root');
if (!root) throw new Error('The page has no root element.');
connect()
  .then(() =>
    createRoot(root).render(
      <StrictMode>
        <App />
      </StrictMode>,
    ),
  )
  // As an ordinary error, so public/splash.js says that the app couldn't start.
  .catch((e) =>
    setTimeout(() => {
      throw e;
    }),
  );
