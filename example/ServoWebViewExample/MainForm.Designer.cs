namespace ServoWebViewExample
{
    partial class MainForm
    {
        /// <summary>
        ///  Required designer variable.
        /// </summary>
        private System.ComponentModel.IContainer components = null;

        /// <summary>
        ///  Clean up any resources.
        /// </summary>
        /// <param name="disposing">true if managed resources should be disposed; otherwise, false.</param>
        protected override void Dispose(bool disposing)
        {
            if (disposing && (components != null))
            {
                components.Dispose();
            }
            base.Dispose(disposing);
        }

        #region Windows Form Designer generated code

        /// <summary>
        ///  Required method for Designer support - do not modify
        ///  the contents of this method with the code editor.
        /// </summary>
        private void InitializeComponent()
        {
            components = new System.ComponentModel.Container();
            AutoScaleMode = AutoScaleMode.Font;
            // Feste Startposition: Windows kaskadiert sonst jede Instanz ein
            // Stueck weiter — schlecht fuer Wiederholtests und Screenshots.
            StartPosition = FormStartPosition.CenterScreen;
            ClientSize = new Size(1000, 640);
            Text = "Servo WebView Shim - Beispiel";
        }

        #endregion
    }
}
