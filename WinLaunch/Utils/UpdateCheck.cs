using System;
using System.Diagnostics;
using System.IO;
using System.Net;
using System.Reflection;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Threading;

namespace WinLaunch
{
    internal static class UpdateCheck
    {
        private const string ReleasesUrl = "https://github.com/Xz3r0-M/WinLaunch/releases/";
        private static readonly DispatcherTimer Timer = new DispatcherTimer { Interval = TimeSpan.FromHours(1) };
        private static Task<Uri> pending;
        private static Version lastPrompt;

        static UpdateCheck()
        {
            Timer.Tick += async (sender, args) => await CheckAsync(MainWindow.WindowRef, false);
        }

        public static void RunThreaded()
        {
            AbortCheckThread();
            if (!Settings.CurrentSettings.CheckForUpdates)
                return;

            if (Settings.CurrentSettings.CheckForUpdatesFrequently)
                Timer.Start();
            _ = CheckAsync(MainWindow.WindowRef, false);
        }

        public static void AbortCheckThread()
        {
            Timer.Stop();
        }

        // GitHub redirects /latest to the latest stable release. No package is downloaded.
        private static async Task<Uri> GetLatestReleaseAsync()
        {
            var request = (HttpWebRequest)WebRequest.Create(ReleasesUrl + "latest");
            request.Method = "HEAD";
            request.AllowAutoRedirect = false;
            request.UserAgent = "WinLaunch/" + Assembly.GetExecutingAssembly().GetName().Version;
            request.Timeout = 10000;

            using (var response = (HttpWebResponse)await request.GetResponseAsync())
            {
                if ((int)response.StatusCode < 300 || (int)response.StatusCode >= 400 || response.Headers["Location"] == null)
                    throw new InvalidDataException("GitHub did not return a release redirect.");

                return new Uri(new Uri(ReleasesUrl + "latest"), response.Headers["Location"]);
            }
        }

        private static Version ReleaseVersion(Uri page)
        {
            const string prefix = ReleasesUrl + "tag/";
            if (!page.AbsoluteUri.StartsWith(prefix, StringComparison.OrdinalIgnoreCase))
                throw new FormatException("Unexpected GitHub release page.");

            string tag = page.AbsoluteUri.Substring(prefix.Length);
            if (tag.StartsWith("v", StringComparison.OrdinalIgnoreCase))
                tag = tag.Substring(1);

            Version parsed;
            if (!Version.TryParse(tag, out parsed))
                throw new FormatException("Invalid GitHub release version.");

            return new Version(parsed.Major, parsed.Minor, Math.Max(0, parsed.Build), Math.Max(0, parsed.Revision));
        }

        public static async Task CheckAsync(Window owner, bool manual)
        {
            if (owner == null || (!manual && pending != null))
                return;

            if (pending == null)
                pending = GetLatestReleaseAsync();

            try
            {
                Uri releasePage = await pending;
                Version latest = ReleaseVersion(releasePage);
                Version current = Assembly.GetExecutingAssembly().GetName().Version;

                if (latest <= current)
                {
                    if (manual)
                        ModernDialog.Show(owner, TranslationSource.Instance["LatestVersion"], "WinLaunch", MessageBoxButton.OK, MessageBoxImage.Information);
                    return;
                }

                if (!manual && latest == lastPrompt)
                    return;

                lastPrompt = latest;
                string message = TranslationSource.Instance["UpdateAvailableInfo"] + "\n\nVersion " + latest;
                if (ModernDialog.Show(owner, message, TranslationSource.Instance["UpdateAvailable"], MessageBoxButton.YesNo,
                    MessageBoxImage.Question, MessageBoxResult.No) == MessageBoxResult.Yes)
                {
                    Process.Start(new ProcessStartInfo(releasePage.AbsoluteUri) { UseShellExecute = true });
                }
            }
            catch (Exception ex)
            {
                Debug.WriteLine(ex);
                if (manual)
                    ModernDialog.Show(owner, TranslationSource.Instance["UpdateError"], "WinLaunch", MessageBoxButton.OK, MessageBoxImage.Error);
            }
            finally
            {
                pending = null;
            }
        }
    }
}
