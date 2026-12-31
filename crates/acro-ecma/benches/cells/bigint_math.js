function run(){let a=1n,b=1n;for(let i=0;i<4000;i++){const t=a+b;a=b;b=t%(1n<<200n);}return String(b);}run()
