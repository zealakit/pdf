export const DEFAULT_LATEX_SAMPLE = `\\documentclass{article}
\\usepackage[margin=54pt]{geometry}
\\usepackage{booktabs}
\\usepackage{hyperref}

\\title{Báo cáo Kỹ thuật Tiếng Việt}
\\author{Zealakit PDF Engine}
\\newcommand{\\engine}{@zealakit/pdf/latex}

\\begin{document}
\\maketitle

\\section{Tổng quan kiến trúc}
Biên dịch \\textbf{LaTeX} sang PDF vector thuần WebAssembly với \\texttt{\\engine}, hỗ trợ Unicode Tiếng Việt đầy đủ và công thức toán học nội dòng $E = mc^2$.

\\begin{itemize}
  \\item Thực thi hoàn toàn trong sandbox (chặn \\texttt{write18} và đọc file hệ thống)
  \\item Hỗ trợ bảng \\textbf{booktabs}, danh sách và \\href{https://zealakit.dev}{liên kết an toàn}
\\end{itemize}

\\begin{tabular}{lr}
\\toprule
Hạng mục & Giá trị \\\\
\\midrule
Hiệu năng & 99\\% \\\\
Định dạng & PDF Vector \\\\
\\bottomrule
\\end{tabular}

\\end{document}
`;
