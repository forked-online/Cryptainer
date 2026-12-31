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
connect().then(() =>
  createRoot(root).render(
    <StrictMode>
      <App />
    </StrictMode>,
  ),
);
