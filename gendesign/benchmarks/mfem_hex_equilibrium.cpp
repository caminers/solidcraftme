// Independent axis-aligned orthotropic Hex8 reference on identical explicit mesh/loads/restraints.
// External benchmark only; MFEM is not linked into the Rust application.
#include "mfem.hpp"
#include <fstream>
#include <iomanip>
#include <iostream>
#include <vector>
#include <cmath>
struct C {int node,axis;double value;};
struct F {int node;double value[3];};
// Form the fourth-order rotated tensor directly from engineering constants.
// The material is synthetic and the mesh is not geometrically qualified.
class OrthotropicIntegrator : public mfem::BilinearFormIntegrator {
 double C[3][3][3][3]{};
 public:
 OrthotropicIntegrator() {
  const double E[3]={3e9,2.7e9,1.8e9}, G[3]={1e9,0.7e9,0.7e9};
  mfem::DenseMatrix S(3),D(3);S=0.;for(int i=0;i<3;i++)S(i,i)=1/E[i];
  S(0,1)=S(1,0)=-0.2/E[0]; S(1,2)=S(2,1)=-0.15/E[1]; S(2,0)=S(0,2)=-0.1/E[2];
  mfem::CalcInverse(S,D);double local[3][3][3][3]{};
  for(int i=0;i<3;i++)for(int j=0;j<3;j++)local[i][i][j][j]=D(i,j);
  const int a[3]={0,1,2},b[3]={1,2,0};
  for(int p=0;p<3;p++){int i=a[p],j=b[p];local[i][j][i][j]=local[i][j][j][i]=local[j][i][i][j]=local[j][i][j][i]=G[p];}
  double c=1.,s=0.;double R[3][3]={{c,-s,0},{s,c,0},{0,0,1}};
  for(int i=0;i<3;i++)for(int j=0;j<3;j++)for(int k=0;k<3;k++)for(int l=0;l<3;l++)
   for(int p=0;p<3;p++)for(int q=0;q<3;q++)for(int r=0;r<3;r++)for(int t=0;t<3;t++) C[i][j][k][l]+=R[i][p]*R[j][q]*R[k][r]*R[l][t]*local[p][q][r][t];
 }
 void AssembleElementMatrix(const mfem::FiniteElement &el,mfem::ElementTransformation &T,mfem::DenseMatrix &A) override {
  int n=el.GetDof();A.SetSize(3*n);A=0.;mfem::DenseMatrix deriv(n,3),grad(n,3);
  const mfem::IntegrationRule &rule=mfem::IntRules.Get(el.GetGeomType(),2);
  for(int z=0;z<rule.GetNPoints();z++){const auto &ip=rule.IntPoint(z);T.SetIntPoint(&ip);el.CalcDShape(ip,deriv);mfem::Mult(deriv,T.InverseJacobian(),grad);double w=ip.weight*T.Weight();
   for(int a=0;a<3;a++)for(int b=0;b<3;b++)for(int i=0;i<n;i++)for(int j=0;j<n;j++)for(int k=0;k<3;k++)for(int l=0;l<3;l++) A(a*n+i,b*n+j)+=w*grad(i,k)*C[a][k][b][l]*grad(j,l);
  }
 }
};
int main(int argc,char**argv){
    if(argc!=3)return 2;std::ifstream in(argv[1]);int nv,ne,nc,nf;if(!(in>>nv>>ne>>nc>>nf)||nv<4||ne<1||nc<0||nf<0)return 2;
    mfem::Mesh mesh(3,nv,ne);for(int i=0;i<nv;i++){double x,y,z;in>>x>>y>>z;mesh.AddVertex(x,y,z);}for(int i=0;i<ne;i++){int v[8];for(int &n:v)in>>n;mesh.AddHex(v,1);}mesh.FinalizeTopology();mesh.Finalize(true,true);
    std::vector<C> cs(nc);for(auto &c:cs)in>>c.node>>c.axis>>c.value;std::vector<F> fs(nf);for(auto &f:fs)in>>f.node>>f.value[0]>>f.value[1]>>f.value[2];if(!in)return 2;
    mfem::H1_FECollection fec(1,3);mfem::FiniteElementSpace space(&mesh,&fec,3);mfem::Array<int> essential,vdofs;
    mfem::GridFunction u(&space);u=0.0;for(const auto &c:cs){space.GetVertexVDofs(c.node,vdofs);if(vdofs.Size()!=3||c.axis<0||c.axis>2)return 2;essential.Append(vdofs[c.axis]);u[vdofs[c.axis]]=c.value;}essential.Sort();essential.Unique();
    mfem::LinearForm load(&space);load=0.0;for(const auto &f:fs){space.GetVertexVDofs(f.node,vdofs);for(int i=0;i<3;i++)load[vdofs[i]]+=f.value[i];}
    mfem::Vector original_load(load);
    mfem::BilinearForm form(&space);form.AddDomainIntegrator(new OrthotropicIntegrator());form.Assemble();
    mfem::SparseMatrix A;mfem::Vector b,x;form.FormLinearSystem(essential,u,load,A,x,b);mfem::GSSmoother pre(A);mfem::CGSolver cg;cg.SetOperator(A);cg.SetPreconditioner(pre);cg.SetRelTol(1e-10);cg.SetAbsTol(0.0);cg.SetMaxIter(20000);cg.SetPrintLevel(0);cg.Mult(b,x);if(!cg.GetConverged())return 1;
    mfem::Vector residual(b.Size());A.Mult(x,residual);residual-=b;const double relative=residual.Norml2()/b.Norml2();form.RecoverFEMSolution(x,load,u);
    // FormLinearSystem eliminates essential entries in load; use the saved
    // original vector and MFEM's full (uneliminated) matrix for reactions.
    mfem::Vector full_residual(space.GetVSize());form.FullMult(u,full_residual);full_residual-=original_load;
    std::vector<bool> fixed(space.GetVSize(),false);for(int i=0;i<essential.Size();i++)fixed[essential[i]]=true;
    double applied[3]={},reactions[3]={},force_balance[3]={},moment_balance[3]={};
    double force_scale=0.,moment_scale=0.,free_residual_sq=0.,free_load_sq=0.;
    for(int n=0;n<nv;n++){
        space.GetVertexVDofs(n,vdofs);const double* p=mesh.GetVertex(n);double f[3],r[3];
        for(int k=0;k<3;k++){
            const int d=vdofs[k];f[k]=original_load[d];r[k]=fixed[d]?full_residual[d]:0.;
            applied[k]+=f[k];reactions[k]+=r[k];force_balance[k]+=f[k]+r[k];
            if(!fixed[d]){free_residual_sq+=full_residual[d]*full_residual[d];free_load_sq+=f[k]*f[k];}
        }
        const double load_m[3]={p[1]*f[2]-p[2]*f[1],p[2]*f[0]-p[0]*f[2],p[0]*f[1]-p[1]*f[0]};
        const double reaction_m[3]={p[1]*r[2]-p[2]*r[1],p[2]*r[0]-p[0]*r[2],p[0]*r[1]-p[1]*r[0]};
        for(int k=0;k<3;k++)moment_balance[k]+=load_m[k]+reaction_m[k];
        force_scale+=std::sqrt(f[0]*f[0]+f[1]*f[1]+f[2]*f[2]);
        moment_scale+=std::sqrt(load_m[0]*load_m[0]+load_m[1]*load_m[1]+load_m[2]*load_m[2]);
    }
    if(force_scale<=1e-12||moment_scale<=1e-12||free_load_sq<=1e-24)return 3;
    std::ofstream displacement(argv[2]);displacement<<std::setprecision(17);for(int n=0;n<nv;n++){space.GetVertexVDofs(n,vdofs);displacement<<u[vdofs[0]]<<" "<<u[vdofs[1]]<<" "<<u[vdofs[2]]<<"\n";}
    auto vec=[](const double* v){std::cout<<"["<<v[0]<<","<<v[1]<<","<<v[2]<<"]";};
    std::cout<<std::setprecision(17)<<"{\"fixture\":\"orthotropic_hex_equilibrium_research_only\",\"applied_work_j\":"<<(original_load*u)
      <<",\"free_relative_residual\":"<<relative<<",\"original_free_relative_residual\":"<<std::sqrt(free_residual_sq/free_load_sq)
      <<",\"iterations\":"<<cg.GetNumIterations()<<",\"applied_force_n\":";vec(applied);
    std::cout<<",\"reaction_force_n\":";vec(reactions);std::cout<<",\"force_imbalance_n\":";vec(force_balance);
    std::cout<<",\"moment_imbalance_nm\":";vec(moment_balance);std::cout<<",\"force_scale_n\":"<<force_scale<<",\"moment_scale_nm\":"<<moment_scale<<"}\n";
    return relative<=1e-8?0:1;
}
