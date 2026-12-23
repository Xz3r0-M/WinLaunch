using System;
using System.Collections.Generic;
using System.IO;
using System.Reflection;
using System.Windows;

namespace WinLaunch
{
    partial class App : Application
    {
        public App()
        {
            AppDomain.CurrentDomain.AssemblyResolve += ResolveLanguageAssembly;
        }

        private static Assembly ResolveLanguageAssembly(object sender, ResolveEventArgs args)
        {
            AssemblyName requested = new AssemblyName(args.Name);
            if (!requested.Name.Equals("WinLaunch.resources", StringComparison.OrdinalIgnoreCase) || requested.CultureInfo == null)
                return null;

            string culture = requested.CultureInfo.Name;
            string path = Path.Combine(AppPaths.Root, "language", culture, "WinLaunch.resources.dll");
            return File.Exists(path) ? Assembly.LoadFrom(path) : null;
        }

        private void Application_Startup(object sender, StartupEventArgs e)
        {

            bool Hide = false;
            bool Add = false;

            try
            {
                foreach (string arg in e.Args)
                {
                    if (arg.ToLower() == "-add")
                    {
                        WinLaunch.MainWindow.AddFiles = new List<string>();
                        Add = true;
                    }
                    else if (arg.ToLower() == "-hide")
                    {
                        Hide = true;
                    }
                    else
                    {
                        if (Add)
                        {
                            WinLaunch.MainWindow.AddFiles.Add(arg);
                        }
                    }
                }
            }
            catch (Exception ex)
            {
                CrashReporter.Report(ex);
                ModernDialog.Show(ex.Message);
            }

            WinLaunch.MainWindow.StartHidden = Hide;

        }
    }
}