// tauri-stub.js
// Mock Tauri invoke fallback for browser-only usage
// When window.__TAURI__ is undefined, these mock functions return sample data
// so UI screens work in a plain browser environment.

// ===== Category API Mocks =====

export async function mockListCategories(): Promise<{
  success: boolean;
  data?: any[];
  error?: string;
}> {
  return {
    success: true,
    data: [
      { id: 1, name: 'Action', mangaCount: 12 },
      { id: 2, name: 'Comedy', mangaCount: 8 },
      { id: 3, name: 'Drama', mangaCount: 5 },
    ],
    error: null,
  };
}

export async function mockAddCategory(name: string): Promise<{
  success: boolean;
  data?: any;
  error?: string;
}> {
  return {
    success: true,
    data: { id: Date.now(), name, mangaCount: 0 },
    error: null,
  };
}

// ===== Updates API Mocks =====

export type Update = {
  id: number;
  mangaTitle: string;
  chapterNumber: number;
  chapterTitle: string;
  timestamp: string;
  downloadState: string;
};

export async function mockListUpdates(): Promise<{
  success: boolean;
  data?: Update[];
  error?: string;
}> {
  const today = new Date();
  today.setHours(0, 0, 0, 0);

  return {
    success: true,
    data: [
      {
        id: 1,
        mangaTitle: 'One Piece',
        chapterNumber: 1080,
        chapterTitle: 'The Final Saga',
        timestamp: today.toISOString(),
        downloadState: 'Downloaded',
      },
      {
        id: 2,
        mangaTitle: 'Attack on Titan',
        chapterNumber: 139,
        chapterTitle: 'The End of the Story',
        timestamp: new Date(today.getTime() - 86400000).toISOString(), // yesterday
        downloadState: 'Available',
      },
      {
        id: 3,
        mangaTitle: 'Naruto',
        chapterNumber: 700,
        chapterTitle: 'The Seventh Hokage',
        timestamp: new Date(today.getTime() - 172800000).toISOString(), // 2 days ago
        downloadState: 'Downloading',
      },
    ],
    error: null,
  };
}

// ===== History API Mocks =====

export type HistoryEntry = {
  id: number;
  mangaTitle: string;
  chapterNumber: number;
  chapterTitle: string;
  timestamp: string;
  readTime: string;
};

export async function mockListHistory(): Promise<{
  success: boolean;
  data?: HistoryEntry[];
  error?: string;
}> {
  const today = new Date();
  today.setHours(0, 0, 0, 0);

  return {
    success: true,
    data: [
      {
        id: 1,
        mangaTitle: 'One Piece',
        chapterNumber: 1079,
        chapterTitle: 'Wano Country',
        timestamp: new Date(today.getTime() - 86400000).toISOString(),
        readTime: 'Read 4h 20m ago',
      },
      {
        id: 2,
        mangaTitle: 'Attack on Titan',
        chapterNumber: 138,
        chapterTitle: 'See You Later',
        timestamp: new Date(today.getTime() - 172800000).toISOString(),
        readTime: 'Read 2d 4h ago',
      },
      {
        id: 3,
        mangaTitle: 'Naruto',
        chapterNumber: 699,
        chapterTitle: 'The Final Battle',
        timestamp: new Date(today.getTime() - 345600000).toISOString(),
        readTime: 'Read 4d 8h ago',
      },
    ],
    error: null,
  };
}

export async function mockResetHistory(): Promise<{
  success: boolean;
  data?: any;
  error?: string;
}> {
  return {
    success: true,
    data: { reset: true },
    error: null,
  };
}

// ===== Global invoke wrapper =====
// This is called by the screens when window.__TAURI__ is available
// Falls back to mock functions when running in a browser

export function setupTauriInvoke() {
  // The screens already handle the fallback inside their DOMContentLoaded
  // This function is here for reference if needed elsewhere
  return async function invoke(
    command: string,
    params?: any
  ): Promise<{
    success: boolean;
    data?: any;
    error?: string;
  }> {
    if (window.__TAURI__?.core?.invoke) {
      return await window.__TAURI__.core.invoke(command, params);
    }

    // Mock fallback based on command
    switch (command) {
      case 'list_categories':
        return mockListCategories();
      case 'add_category':
        return mockAddCategory(params?.name || '');
      case 'list_updates':
        return mockListUpdates();
      case 'list_history':
        return mockListHistory();
      case 'reset_history':
        return mockResetHistory();
      default:
        return { success: false, error: `Unknown command: ${command}` };
    }
  };
}