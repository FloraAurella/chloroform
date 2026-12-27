const gemPaths = {
  search: 'M18 10.5a7.5 7.5 0 1 1-15 0 7.5 7.5 0 0 1 15 0ZM16 16l5 5',
  panel: 'M6 3.5h12q3 0 3 3v11q0 3-3 3H6q-3 0-3-3v-11q0-3 3-3ZM9 4v16',
  star: 'M12 2Q14 10 22 12Q14 14 12 22Q10 14 2 12Q10 10 12 2Z',
  new: 'M10 5H9a7.5 7.5 0 1 0 0 15h4a7.5 7.5 0 0 0 7.5-7M10.5 10.3l7.1-7.1a2.1 2.1 0 0 1 3 3l-7.2 7.1-4.3 1.4Z',
  grid: 'M5 3h3q1.5 0 1.5 1.5V8Q9.5 9.5 8 9.5H4.5Q3 9.5 3 8V4.5Q3 3 5 3ZM16 3h3q2 0 2 2v3q0 1.5-2 1.5h-3q-1.5 0-1.5-1.5V5Q14.5 3 16 3ZM3 16q0-1.5 2-1.5h3q1.5 0 1.5 1.5v3q0 2-1.5 2H5q-2 0-2-2ZM14.5 16q0-1.5 1.5-1.5h3q2 0 2 1.5v3q0 2-2 2h-3q-1.5 0-1.5-2Z',
  clock: 'M21.5 12a9.5 9.5 0 1 1-19 0 9.5 9.5 0 0 1 19 0ZM12 6v6l4 3',
  custom: 'M8 3.5h8q1 0 1.7 1.3l3.7 6q.7 1.2 0 2.4l-3.7 6q-.7 1.3-1.7 1.3H8q-1 0-1.7-1.3l-3.7-6q-.7-1.2 0-2.4l3.7-6Q7 3.5 8 3.5ZM15 12a3 3 0 1 1-6 0 3 3 0 1 1 6 0Z',
  plus: 'M4 12h16M12 4v16',
  menu: 'M3.5 8.5h17M3.5 15.5h17',
  down: 'M6.5 9.5l5.5 5.5 5.5-5.5',
  right: 'M9.5 6.5l5.5 5.5-5.5 5.5',
  filter: 'M5 4h14q1.6 0 .8 1.6l-5.3 6.9v6.2q0 1.2-1.2.6L10 18v-5.5L4.2 5.6Q3.4 4 5 4Z',
  mic: 'M8.5 6a3.5 3.5 0 0 1 7 0v5a3.5 3.5 0 0 1-7 0ZM5 11a7 7 0 0 0 14 0M12 18v4',
  up: 'M3 11h3l4-8q.5-1.5 2-.6c2 1.2.8 4.7.6 6.6H18q3.5 0 2.5 4L19 19q-.5 2-3 2l-10-1H3q-1 0-1-1v-7q0-1 1-1ZM6 11v9',
  copy: 'M10 2.5h7q2 0 2 2v11.5q0 2-2 2h-7q-2 0-2-2V4.5q0-2 2-2ZM5 6.5v12.5q0 2.5 2.5 2.5H15',
  again: 'M20 10a8.5 8.5 0 1 0-.3 5M20 4v6h-6',
  arrow: 'M6 5a4.5 4.5 0 0 0 0 9h13m-4-4 4 4-4 4',
  settings: 'M9 4l1-2h4l1 2 2 1 2-.4 2 3.5-1.5 2V14l1.5 2-2 3.5-2-.5-2 1-1 2h-4l-1-2-2-1-2 .5L3 16l1.5-2v-4L3 8l2-3.5 2 .5ZM15.5 12a3.5 3.5 0 1 1-7 0 3.5 3.5 0 1 1 7 0Z',
  file: 'M5 2.5h9l5 5V21H5ZM14 2.5v5.5h5M9 12.5h6M9 16.5h5',
  run: 'M8 6l-6 6 6 6m8-12 6 6-6 6',
  play: 'M7 4l13 8-13 8Z',
  download: 'M12 4.5v10.5m0 0-3.8-3.8M12 15l3.8-3.8M5 16.5v1.8A1.7 1.7 0 0 0 6.7 20h10.6A1.7 1.7 0 0 0 19 18.3v-1.8',
  pencil: 'M16.2 4.3a2 2 0 0 1 2.8 2.8L8.4 17.7l-3.9 1.1 1.1-3.9Z',
  computer: 'M4 5.5h16A1.5 1.5 0 0 1 21.5 7v8.5A1.5 1.5 0 0 1 20 17H4a1.5 1.5 0 0 1-1.5-1.5V7A1.5 1.5 0 0 1 4 5.5ZM8.5 20.5h7M12 17v3.5',
  terminal: 'M4.5 5.5h15A1.5 1.5 0 0 1 21 7v8.5a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 15.5V7a1.5 1.5 0 0 1 1.5-1.5ZM8.5 20h7',
  wrench: 'M14.7 6.3a4 4 0 0 0-5.4 5.4L4 17a1.5 1.5 0 0 0 2.1 2.1l5.3-5.3a4 4 0 0 0 5.4-5.4l-2.3 2.3-2.1-2.1Z',
  checkCircle: 'M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0ZM8.6 12.2l2.3 2.3 4.6-4.9',
  cloudCheck: 'M7 18h10.2a3.8 3.8 0 0 0 .8-7.5 5.4 5.4 0 0 0-10.3-1.8A4 4 0 0 0 7 18ZM9.6 13.2l1.7 1.7 3.4-3.5',
  undo: 'M8.5 8.5H4.5V4.5M4.5 8.5a7.5 7.5 0 1 1 1.7 8.8',
  redo: 'M15.5 8.5h4V4.5M19.5 8.5a7.5 7.5 0 1 0-1.7 8.8',
  exportDoc: 'M6 3.5h8l4 4v13H6ZM14 3.5v4h4M10 15l4-4m0 0h-3m3 0v3',
  share: 'M18 6a2.2 2.2 0 1 1-4.4 0 2.2 2.2 0 0 1 4.4 0ZM8.4 12a2.2 2.2 0 1 1-4.4 0 2.2 2.2 0 0 1 4.4 0ZM18 18a2.2 2.2 0 1 1-4.4 0 2.2 2.2 0 0 1 4.4 0ZM8.3 10.9l5.3-3.1M8.3 13.1l5.3 3.1',
  expand: 'M15 4.5h4.5V9M9 19.5H4.5V15',
  close: 'M6 6l12 12M18 6 6 18',
  arrowDown: 'M12 5.5v13m0 0-4.8-4.8M12 18.5l4.8-4.8',
  sendUp: 'M12 18.5v-13m0 0-4.8 4.8M12 5.5l4.8 4.8',
  reply: 'M9 8.5 4.5 13 9 17.5M4.5 13h9.5a5 5 0 0 1 5 5v1',
  lyrics: 'M5 5h14a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2ZM8 10h8M8 14h5',
  shareUp: 'M12 4.5v9.5m0-9.5-3.4 3.4M12 4.5l3.4 3.4M5.5 13v5A2 2 0 0 0 7.5 20h9a2 2 0 0 0 2-2v-5',
  volume: 'M4.5 9.5H8l4.5-3.8v12.6L8 14.5H4.5ZM16 9a4.5 4.5 0 0 1 0 6M18.6 6.8a7.8 7.8 0 0 1 0 10.4'
};

let gemSvgSeq = 0;

function gi(name, size = 18) {
  if (name === 'gemini4') {
    const id = `gm4_${++gemSvgSeq}`;
    return `<svg aria-hidden="true" width="${size}" height="${size}" viewBox="0 0 64 64" fill="none">
      <defs>
        <clipPath id="${id}_clip">
          <path d="M32 3C37.2 19.8 44.2 26.8 61 32C44.2 37.2 37.2 44.2 32 61C26.8 44.2 19.8 37.2 3 32C19.8 26.8 26.8 19.8 32 3Z"/>
        </clipPath>
        <radialGradient id="${id}_base" cx="56%" cy="46%" r="58%">
          <stop offset="0%" stop-color="#60A8FF"/>
          <stop offset="52%" stop-color="#3574F8"/>
          <stop offset="100%" stop-color="#2858E0"/>
        </radialGradient>
        <radialGradient id="${id}_top" cx="50%" cy="6%" r="54%">
          <stop offset="0%" stop-color="#FF595E"/>
          <stop offset="48%" stop-color="#F24F6C" stop-opacity=".86"/>
          <stop offset="100%" stop-color="#F24F6C" stop-opacity="0"/>
        </radialGradient>
        <radialGradient id="${id}_left" cx="6%" cy="50%" r="54%">
          <stop offset="0%" stop-color="#FFE052"/>
          <stop offset="46%" stop-color="#FBBF24" stop-opacity=".92"/>
          <stop offset="100%" stop-color="#FBBF24" stop-opacity="0"/>
        </radialGradient>
        <radialGradient id="${id}_bot" cx="50%" cy="94%" r="52%">
          <stop offset="0%" stop-color="#34D399"/>
          <stop offset="50%" stop-color="#19B97E" stop-opacity=".85"/>
          <stop offset="100%" stop-color="#19B97E" stop-opacity="0"/>
        </radialGradient>
        <radialGradient id="${id}_core" cx="54%" cy="48%" r="32%">
          <stop offset="0%" stop-color="#B9DEFF" stop-opacity=".82"/>
          <stop offset="100%" stop-color="#60A8FF" stop-opacity="0"/>
        </radialGradient>
      </defs>
      <g clip-path="url(#${id}_clip)">
        <rect width="64" height="64" fill="url(#${id}_base)"/>
        <rect width="64" height="64" fill="url(#${id}_top)"/>
        <rect width="64" height="64" fill="url(#${id}_left)"/>
        <rect width="64" height="64" fill="url(#${id}_bot)"/>
        <rect width="64" height="64" fill="url(#${id}_core)"/>
      </g>
    </svg>`;
  }
  if (name === 'sparkCluster') {
    return `<svg aria-hidden="true" class="gm-spark-cluster" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none">
      <g fill="#9BB5FF">
        <circle cx="6.2" cy="9.2" r="1.15"/><circle cx="8.6" cy="7.5" r=".9"/><circle cx="8.8" cy="10.7" r=".85"/><circle cx="4.4" cy="11.2" r=".75"/>
      </g>
      <g fill="#B3C8FF">
        <circle cx="15.8" cy="7.2" r="1.25"/><circle cx="18.3" cy="8.4" r=".9"/><circle cx="15.2" cy="9.8" r=".85"/><circle cx="13.5" cy="6.2" r=".75"/>
      </g>
      <g fill="#7C9BFF">
        <circle cx="11.5" cy="15.8" r="1.2"/><circle cx="14.1" cy="15.1" r=".85"/><circle cx="9.2" cy="16.8" r=".8"/><circle cx="12.2" cy="18.2" r=".75"/>
      </g>
    </svg>`;
  }
  if (name === 'googleG') {
    return `<svg aria-hidden="true" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none">
      <path fill="#4285F4" d="M21.8 12.2c0-.7-.1-1.4-.2-2H12v3.9h5.5a4.7 4.7 0 0 1-2 3.1v2.6h3.3c1.9-1.8 3-4.4 3-7.6Z"/>
      <path fill="#34A853" d="M12 22c2.8 0 5.1-.9 6.8-2.5l-3.3-2.6c-.9.6-2.1 1-3.5 1-2.7 0-5-1.8-5.8-4.3H2.8v2.7A10 10 0 0 0 12 22Z"/>
      <path fill="#FBBC05" d="M6.2 13.6a6 6 0 0 1 0-3.2V7.7H2.8a10 10 0 0 0 0 8.6l3.4-2.7Z"/>
      <path fill="#EA4335" d="M12 6.1c1.5 0 2.9.5 3.9 1.5l2.9-2.9A10 10 0 0 0 2.8 7.7l3.4 2.7C7 7.9 9.3 6.1 12 6.1Z"/>
    </svg>`;
  }
  if (name === 'banana') {
    return `<svg aria-hidden="true" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none">
      <path d="M12.3 3.5c.8 1.5 1 4.2-.2 7.2-1.3 3.2-4.1 5.6-7.6 6.3-.8.2-1.1 1.1-.4 1.6 2.6 1.8 6.5 1.8 9.8-.5 3.4-2.4 5-6.6 3.7-11.1-.3-1.1-1-2.2-1.7-3.1-.5-.6-1.4-.5-1.8.1-.4.6-.7.8-1.1.3-.3-.4-.9-.3-.7-.8Z" fill="#F8C846"/>
      <path d="M14.3 4.4c1.3 3.4.5 7.4-2.2 10.3-1.8 1.9-4.1 3-6.4 3.2 2.4.9 5.5.6 8-1.2 2.7-1.9 4.1-5.4 3-9.3-.3-1.1-1-2.2-1.7-3.1-.3-.4-.8-.3-.7.1Z" fill="#DF9E23"/>
      <path d="M13 3.2l1.6-1.2 1.1 1.1-1.3 1.4Z" fill="#5D432C"/>
    </svg>`;
  }
  if (name === 'gmailM') {
    return `<svg aria-hidden="true" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none"><path d="M3 7.5v10a1.5 1.5 0 0 0 1.5 1.5H7v-7.8L3 8.2Z" fill="#4285F4"/><path d="M17 19h2.5a1.5 1.5 0 0 0 1.5-1.5v-10l-4 3.7Z" fill="#34A853"/><path d="M17 11.2V6.3l2.6-2a1.4 1.4 0 0 1 2.2 1.1v2.8Z" fill="#FBBC05"/><path d="M7 11.2V6.3L12 10l5-3.7v4.9L12 15Z" fill="#EA4335"/><path d="M2.2 5.4a1.4 1.4 0 0 1 2.2-1.1L7 6.3v4.9L2.2 8.2Z" fill="#C5221F"/></svg>`;
  }
  if (name === 'tempChat') {
    return `<svg aria-hidden="true" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
      <path stroke-dasharray="3.2 3.2" d="M12 3.5a8.5 8.5 0 1 0 8.5 8.5"/>
      <path d="M12.2 11.8l6.2-6.2a1.7 1.7 0 0 1 2.4 2.4l-6.2 6.2-3.2.8Z"/>
    </svg>`;
  }
  if (name === 'stop') {
    return `<svg aria-hidden="true" width="${size}" height="${size}" viewBox="0 0 24 24" fill="currentColor">
      <rect x="6.5" y="6.5" width="11" height="11" rx="2.4"/>
    </svg>`;
  }
  if (name === 'playSolid') {
    return `<svg aria-hidden="true" width="${size}" height="${size}" viewBox="0 0 24 24" fill="currentColor">
      <path d="M8.5 6.2v11.6a1 1 0 0 0 1.5.86l9.8-5.8a1 1 0 0 0 0-1.72L10 5.34a1 1 0 0 0-1.5.86Z"/>
    </svg>`;
  }

  const dots = name === 'dots' || name === 'more';
  const shape = dots
    ? [5, 12, 19].map(x => `<circle cx="${x}" cy="12" r="1.45" fill="currentColor" stroke="none"/>`).join('')
    : `<path d="${gemPaths[name === 'dislike' ? 'up' : name]}"/>`;
  const angle = name === 'dots' ? 90 : name === 'dislike' ? 180 : 0;
  return `<svg aria-hidden="true" width="${size}" height="${size}" viewBox="0 0 24 24" stroke="currentColor" stroke-width="1.55" stroke-linejoin="round" stroke-linecap="round" fill="none"><g transform="rotate(${angle} 12 12)">${shape}</g></svg>`;
}
