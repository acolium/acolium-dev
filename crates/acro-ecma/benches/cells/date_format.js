function run(){let s=0;for(let i=0;i<8000;i++){const d=new Date(86400000*i+i*1000);s+=d.toISOString().length+d.getUTCDate()+(i*1.2345).toFixed(2).length+(i/7).toString().length;}return s;}run()
