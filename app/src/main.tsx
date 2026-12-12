import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import '@fontsource-variable/inter'
import '@fontsource-variable/space-grotesk'
import './styles/tokens.css'
import './index.css'
import './i18n'
import App from './App.tsx'
import { AppUpdateProvider } from './update/AppUpdateProvider'

const queryClient = new QueryClient({
  defaultOptions: {
    // Data comes from the local backend: no refetch on window focus, one retry at most.
    queries: { refetchOnWindowFocus: false, retry: 1, staleTime: 60_000 },
  },
})

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <QueryClientProvider client={queryClient}>
      <AppUpdateProvider>
        <App />
      </AppUpdateProvider>
    </QueryClientProvider>
  </StrictMode>,
)
