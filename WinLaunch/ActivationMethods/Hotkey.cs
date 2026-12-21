using System.ComponentModel;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Windows.Interop;

namespace System.Windows.Input
{
    internal sealed class HotKeyEventArgs : EventArgs
    {
        public HotKey Hotkey { get; }

        public HotKeyEventArgs(HotKey hotkey)
        {
            Hotkey = hotkey;
        }
    }

    // One registration per WinLaunch window. Both the HWND and the registration
    // belong to the UI thread; a finalizer must never call UnregisterHotKey.
    internal sealed class HotKey : IDisposable
    {
        public enum ModifierKeys { Alt = 1, Control = 2, Shift = 4, Win = 8 }
        private const int WM_HOTKEY = 0x0312;
        private const int Id = 0x574C; // application IDs must be in 0x0000..0xBFFF
        private readonly HwndSource source;
        private readonly IntPtr handle;
        private bool disposed;

        [DllImport("user32.dll", SetLastError = true)]
        private static extern bool RegisterHotKey(IntPtr hwnd, int id, int modifiers, int key);

        [DllImport("user32.dll", SetLastError = true)]
        private static extern bool UnregisterHotKey(IntPtr hwnd, int id);

        public Key Key { get; }
        public ModifierKeys Modifiers { get; }
        public event EventHandler<HotKeyEventArgs> HotKeyPressed;

        public HotKey(HwndSource source, Key key, ModifierKeys modifiers)
        {
            this.source = source ?? throw new ArgumentNullException(nameof(source));
            source.Dispatcher.VerifyAccess();
            handle = source.Handle;
            if (handle == IntPtr.Zero) throw new InvalidOperationException("Window has no handle.");
            Key = key;
            Modifiers = modifiers;
            if (!RegisterHotKey(handle, Id, (int)modifiers, KeyInterop.VirtualKeyFromKey(key)))
                throw new Win32Exception(Marshal.GetLastWin32Error());
            try
            {
                source.AddHook(WndProc);
            }
            catch
            {
                UnregisterHotKey(handle, Id);
                throw;
            }
        }

        public bool Matches(HwndSource window, Key key, ModifierKeys modifiers)
        {
            return !disposed && source == window && handle == window.Handle && Key == key && Modifiers == modifiers;
        }

        private IntPtr WndProc(IntPtr hwnd, int msg, IntPtr wParam, IntPtr lParam, ref bool handled)
        {
            if (!disposed && msg == WM_HOTKEY && wParam == (IntPtr)Id)
                HotKeyPressed?.Invoke(this, new HotKeyEventArgs(this));
            return IntPtr.Zero;
        }

        public void Dispose()
        {
            if (disposed) return;
            source.Dispatcher.VerifyAccess();
            disposed = true;
            HotKeyPressed = null;
            if (source.IsDisposed) return;
            source.RemoveHook(WndProc);
            if (!UnregisterHotKey(handle, Id))
                Trace.TraceWarning("UnregisterHotKey failed: {0}", Marshal.GetLastWin32Error());
        }
    }
}
